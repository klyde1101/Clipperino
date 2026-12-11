pub mod analyzer;
pub mod downloader;
pub mod javguru;
pub mod models;
pub mod settings;
pub mod sidecar;
#[cfg(test)]
mod security_tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use tokio::sync::{Mutex, RwLock};

use crate::analyzer::{analyze_media_url, detect_platform, validate_media_url};
use crate::downloader::{sweep_stale_job_dirs, DownloadManager};
use crate::models::{
    AppSettings, DownloadSelectionItem, DownloadTaskState, MediaAnalysis, SidecarStatus,
    YtDlpUpdateInfo,
};
use crate::settings::{load_settings, save_settings};
use crate::sidecar::{
    check_sidecars, check_yt_dlp_update, kill_process_tree, kill_process_tree_sync,
    update_yt_dlp_sidecar,
};

const ANALYZE_COOLDOWN: Duration = Duration::from_secs(2);

struct AppState {
    settings: RwLock<AppSettings>,
    downloads: Arc<DownloadManager>,
    active_analysis_pid: Arc<Mutex<Option<u32>>>,
    last_analysis_at: Arc<Mutex<Option<Instant>>>,
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.read().await.clone())
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    new_settings: AppSettings,
) -> Result<AppSettings, String> {
    let saved = save_settings(&app, &new_settings)?;
    state.downloads.limiter.set_limit(saved.max_concurrency).await;
    let mut guard = state.settings.write().await;
    *guard = saved.clone();
    Ok(saved)
}

#[tauri::command]
async fn get_sidecar_status(app: AppHandle) -> Result<SidecarStatus, String> {
    Ok(check_sidecars(&app).await)
}

#[tauri::command]
fn detect_supported_url(url: String) -> Option<String> {
    detect_platform(&url).map(|p| p.to_string())
}

#[tauri::command]
async fn analyze_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<MediaAnalysis, String> {
    // Validate URL before consuming the 2s rate-limit cooldown so rejected inputs fail fast
    validate_media_url(&url)?;
    {
        let mut last = state.last_analysis_at.lock().await;
        if let Some(prev) = *last {
            if prev.elapsed() < ANALYZE_COOLDOWN {
                return Err(
                    "Rate-limit protection: please wait 2 seconds between URL analyses."
                        .to_string(),
                );
            }
        }
        *last = Some(Instant::now());
    }
    let settings = state.settings.read().await.clone();
    analyze_media_url(&app, &url, &settings, state.active_analysis_pid.clone()).await
}

#[tauri::command]
async fn cancel_analysis(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(pid) = state.active_analysis_pid.lock().await.take() {
        kill_process_tree(pid).await;
    }
    Ok(())
}

#[tauri::command]
async fn start_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<DownloadSelectionItem>,
) -> Result<Vec<DownloadTaskState>, String> {
    let settings = state.settings.read().await.clone();
    state
        .downloads
        .enqueue_batch(app, items, settings)
        .await
}

#[tauri::command]
async fn get_download_tasks(state: State<'_, AppState>) -> Result<Vec<DownloadTaskState>, String> {
    Ok(state.downloads.list_tasks().await)
}

#[tauri::command]
async fn cancel_download(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    state.downloads.cancel_task(&app, &task_id).await
}

#[tauri::command]
async fn cancel_all_downloads(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.downloads.cancel_all(&app).await
}

#[tauri::command]
async fn clear_finished_downloads(
    state: State<'_, AppState>,
) -> Result<Vec<DownloadTaskState>, String> {
    Ok(state.downloads.clear_finished().await)
}

#[tauri::command]
async fn retry_download(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<DownloadTaskState, String> {
    let settings = state.settings.read().await.clone();
    state.downloads.retry_task(app, task_id, settings).await
}

#[tauri::command]
async fn check_yt_dlp_latest(app: AppHandle) -> Result<YtDlpUpdateInfo, String> {
    check_yt_dlp_update(&app).await
}

#[tauri::command]
async fn update_yt_dlp(app: AppHandle) -> Result<YtDlpUpdateInfo, String> {
    update_yt_dlp_sidecar(&app).await
}

#[tauri::command]
async fn has_active_downloads(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.downloads.has_active_tasks().await)
}

#[tauri::command]
async fn shutdown_active_tasks(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Some(pid) = state.active_analysis_pid.lock().await.take() {
        kill_process_tree(pid).await;
    }
    let out_dir = {
        let s = state.settings.read().await;
        let trimmed = s.output_dir.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        }
    };
    state
        .downloads
        .shutdown_all(&app, out_dir.as_deref())
        .await;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let initial_settings = load_settings(app.handle());
            let initial_concurrency = initial_settings.max_concurrency;
            let initial_out_dir = PathBuf::from(initial_settings.output_dir.trim());

            // Sweep leftover `job-*` folders from prior crashes in background (Q4)
            std::thread::spawn(move || {
                let opt = if initial_out_dir.as_os_str().is_empty() {
                    None
                } else {
                    Some(initial_out_dir.as_path())
                };
                let _ = sweep_stale_job_dirs(opt);
            });

            let history_path = app
                .path()
                .app_config_dir()
                .ok()
                .map(|dir| dir.join("history.json"));
            let state = AppState {
                settings: RwLock::new(initial_settings),
                downloads: Arc::new(DownloadManager::new(initial_concurrency, history_path)),
                active_analysis_pid: Arc::new(Mutex::new(None)),
                last_analysis_at: Arc::new(Mutex::new(None)),
            };
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_sidecar_status,
            detect_supported_url,
            analyze_url,
            cancel_analysis,
            start_downloads,
            get_download_tasks,
            cancel_download,
            cancel_all_downloads,
            clear_finished_downloads,
            retry_download,
            check_yt_dlp_latest,
            update_yt_dlp,
            has_active_downloads,
            shutdown_active_tasks,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Clipperino");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                if let Ok(mut pid_guard) = state.active_analysis_pid.try_lock() {
                    if let Some(pid) = pid_guard.take() {
                        kill_process_tree_sync(pid);
                    }
                }
                state.downloads.kill_all_active_pids_sync();
            }
        }
    });
}
