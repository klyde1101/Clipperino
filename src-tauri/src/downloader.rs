use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, BufReader};
use tokio::sync::{Mutex, Notify, RwLock, Semaphore};
use uuid::Uuid;

use crate::analyzer::validate_media_url;
use crate::javguru::{validate_resolved_embed_url, verify_embed_host_is_public};
use crate::models::{AppSettings, DownloadSelectionItem, DownloadTaskState};
use crate::settings::cookie_args;
use crate::sidecar::{
    has_node_runtime, hidden_command, kill_process_tree, kill_process_tree_sync,
    resolve_sidecar_path, sha256_file_hex,
};

const MAX_PER_HOST_CONCURRENCY: usize = 3;
const DOWNLOAD_STALL_TIMEOUT_MS: u64 = 90_000;
const REMUX_MAX_DURATION_MS: u64 = 600_000;
const MAX_OUTPUT_LINE_BYTES: usize = 64 * 1024;
const UNKNOWN_SIZE_MIN_FREE_BYTES: u64 = 1024 * 1024 * 1024;
const DISK_HEADROOM_BYTES: u64 = 512 * 1024 * 1024;
pub const STAGING_DIR_NAME: &str = ".clipperino-tmp";

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(windows)]
mod win_fs {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lpDirectoryName: *const u16,
            lpFreeBytesAvailableToCaller: *mut u64,
            lpTotalNumberOfBytes: *mut u64,
            lpTotalNumberOfFreeBytes: *mut u64,
        ) -> i32;

        fn SetFileAttributesW(lpFileName: *const u16, dwFileAttributes: u32) -> i32;
    }

    fn to_wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn available_disk_space(path: &Path) -> Option<u64> {
        let mut probe = path.to_path_buf();
        while !probe.exists() {
            if !probe.pop() {
                return None;
            }
        }
        let wide = to_wide(probe.as_os_str());
        let mut free_avail: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_avail as *mut u64,
                &mut total as *mut u64,
                &mut total_free as *mut u64,
            )
        };
        if ok != 0 {
            Some(free_avail)
        } else {
            None
        }
    }

    pub fn set_hidden_attribute(path: &Path) {
        let wide = to_wide(path.as_os_str());
        unsafe {
            let _ = SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN);
        }
    }
}

#[cfg(not(windows))]
mod win_fs {
    use std::path::Path;

    pub fn available_disk_space(_path: &Path) -> Option<u64> {
        None
    }

    pub fn set_hidden_attribute(_path: &Path) {}
}

/// Returns available free disk space in bytes on the volume hosting `path`.
pub fn available_disk_space(path: &Path) -> Option<u64> {
    win_fs::available_disk_space(path)
}

/// Computes minimum required free disk space for a batch of downloads (Q2, Q7):
/// `2 * sum(estimated_bytes) + 512 MiB`, with a `1 GiB` floor when any item's size is unknown.
pub fn required_free_space_bytes(items: &[DownloadSelectionItem]) -> u64 {
    let mut known_sum: u64 = 0;
    let mut has_unknown = false;
    for item in items {
        match item.estimated_bytes {
            Some(b) if b > 0 => known_sum = known_sum.saturating_add(b),
            _ => has_unknown = true,
        }
    }
    let known_req = if known_sum > 0 {
        known_sum
            .saturating_mul(2)
            .saturating_add(DISK_HEADROOM_BYTES)
    } else {
        0
    };
    if has_unknown {
        known_req.max(UNKNOWN_SIZE_MIN_FREE_BYTES)
    } else {
        known_req.max(DISK_HEADROOM_BYTES)
    }
}

fn format_bytes_human(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GIB {
        format!("{:.2} GB", bytes as f64 / GIB)
    } else {
        format!("{:.0} MB", bytes as f64 / MIB)
    }
}

/// Preflight check verifying the destination drive has enough free space before starting downloads.
pub fn check_disk_space_preflight(
    output_dir: &Path,
    items: &[DownloadSelectionItem],
) -> Result<(), String> {
    let required = required_free_space_bytes(items);
    if let Some(avail) = available_disk_space(output_dir) {
        if avail < required {
            return Err(format!(
                "Insufficient disk space on destination drive: {} available, {} required (includes 2x staging + headroom).",
                format_bytes_human(avail),
                format_bytes_human(required)
            ));
        }
    }
    Ok(())
}

/// Removes a job staging directory with 5-attempt exponential backoff (~3s total)
/// to handle transient Windows antivirus / child-process file-lock races (Q4).
pub async fn remove_dir_with_retry(dir: &Path) {
    let delays_ms = [100u64, 200, 400, 800, 1500];
    for (idx, delay) in delays_ms.iter().enumerate() {
        match tokio::fs::remove_dir_all(dir).await {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) if idx + 1 < delays_ms.len() => {
                tokio::time::sleep(Duration::from_millis(*delay)).await;
            }
            Err(_) => return,
        }
    }
}

/// Removes `<output_dir>/.clipperino-tmp` automatically once it contains no active job folders.
pub async fn try_remove_empty_staging_root(output_dir: &Path) {
    let staging_root = output_dir.join(STAGING_DIR_NAME);
    let _ = tokio::fs::remove_dir(&staging_root).await;
}

/// Sweeps leftover `job-*` temp directories from previous crashes or forced kills
/// in both legacy `%TEMP%\clipperino-jobs` and `<output_dir>\.clipperino-tmp` (Q4).
pub fn sweep_stale_job_dirs(output_dir: Option<&Path>) -> usize {
    let mut removed = 0usize;
    let mut roots: Vec<(PathBuf, bool)> = vec![(std::env::temp_dir().join("clipperino-jobs"), false)];
    if let Some(out) = output_dir {
        if !out.as_os_str().is_empty() {
            roots.push((out.join(STAGING_DIR_NAME), true));
        }
    }

    for (root, remove_root_if_empty) in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if path.is_dir() && name_str.starts_with("job-") {
                if std::fs::remove_dir_all(&path).is_ok() {
                    removed += 1;
                }
            }
        }
        if remove_root_if_empty {
            let _ = std::fs::remove_dir(&root);
        }
    }
    removed
}

/// Reads a single `\n`-delimited line with a hard memory cap (`max_bytes`),
/// draining any overflow bytes until `\n`/EOF so subsequent lines remain aligned.
async fn read_bounded_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<String>, std::io::Error> {
    let mut collected = Vec::new();
    let mut saw_any = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if !saw_any {
                return Ok(None);
            }
            break;
        }
        saw_any = true;
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let slice = &available[..pos];
            let remaining_cap = max_bytes.saturating_sub(collected.len());
            if remaining_cap > 0 {
                collected.extend_from_slice(&slice[..slice.len().min(remaining_cap)]);
            }
            reader.consume(pos + 1);
            break;
        } else {
            let len = available.len();
            let remaining_cap = max_bytes.saturating_sub(collected.len());
            if remaining_cap > 0 {
                collected.extend_from_slice(&available[..len.min(remaining_cap)]);
            }
            reader.consume(len);
        }
    }
    if collected.ends_with(b"\r") {
        collected.pop();
    }
    Ok(Some(String::from_utf8_lossy(&collected).into_owned()))
}

/// Dynamically configurable Tokio Semaphore concurrency limiter (1..=8).
pub struct ConcurrencyLimiter {
    semaphore: Arc<Semaphore>,
    meta: Arc<Mutex<LimiterMeta>>,
}

struct LimiterMeta {
    current_capacity: usize,
    target_limit: usize,
}

impl ConcurrencyLimiter {
    pub fn new(initial_limit: usize) -> Self {
        let clamped = initial_limit.clamp(1, 8);
        Self {
            semaphore: Arc::new(Semaphore::new(clamped)),
            meta: Arc::new(Mutex::new(LimiterMeta {
                current_capacity: clamped,
                target_limit: clamped,
            })),
        }
    }

    pub async fn acquire_owned(&self) -> Result<tokio::sync::OwnedSemaphorePermit, String> {
        self.semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| "Concurrency semaphore closed".to_string())
    }

    pub async fn set_limit(&self, new_limit: usize) {
        let clamped = new_limit.clamp(1, 8);
        let need_shrink = {
            let mut meta = self.meta.lock().await;
            meta.target_limit = clamped;
            if clamped > meta.current_capacity {
                let delta = clamped - meta.current_capacity;
                self.semaphore.add_permits(delta);
                meta.current_capacity = clamped;
                false
            } else {
                meta.current_capacity > meta.target_limit
            }
        };

        if need_shrink {
            let sem = self.semaphore.clone();
            let meta_arc = self.meta.clone();
            tokio::spawn(async move {
                loop {
                    let should_take = {
                        let meta = meta_arc.lock().await;
                        meta.current_capacity > meta.target_limit
                    };
                    if !should_take {
                        break;
                    }
                    let Ok(permit) = sem.clone().acquire_owned().await else {
                        break;
                    };
                    let mut meta = meta_arc.lock().await;
                    if meta.current_capacity > meta.target_limit {
                        permit.forget();
                        meta.current_capacity -= 1;
                    } else {
                        drop(permit);
                        break;
                    }
                }
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedHistoryEntry {
    state: DownloadTaskState,
    item: Option<DownloadSelectionItem>,
}

struct TaskProgressMeta {
    is_dash_two_leg: bool,
    leg: AtomicU8,
    last_raw_pct: Mutex<f64>,
    prior_leg_bytes: AtomicU64,
    current_leg_max_bytes: AtomicU64,
}

struct TaskCancelHandle {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
    pid: Arc<Mutex<Option<u32>>>,
}

pub struct DownloadManager {
    pub limiter: Arc<ConcurrencyLimiter>,
    tasks: Arc<RwLock<HashMap<String, DownloadTaskState>>>,
    task_order: Arc<RwLock<Vec<String>>>,
    items: Arc<RwLock<HashMap<String, DownloadSelectionItem>>>,
    cancels: Arc<RwLock<HashMap<String, TaskCancelHandle>>>,
    progress_meta: Arc<RwLock<HashMap<String, Arc<TaskProgressMeta>>>>,
    host_limiters: Arc<Mutex<HashMap<String, Arc<Semaphore>>>>,
    ffmpeg_shim_cache: Arc<Mutex<Option<(PathBuf, PathBuf)>>>,
    filename_lock: Arc<Mutex<()>>,
    history_lock: Arc<Mutex<()>>,
    history_path: Option<PathBuf>,
}

impl DownloadManager {
    pub fn new(initial_concurrency: usize, history_path: Option<PathBuf>) -> Self {
        let mut tasks_map = HashMap::new();
        let mut order_vec = Vec::new();
        let mut items_map = HashMap::new();

        if let Some(ref path) = history_path {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(entries) = serde_json::from_str::<Vec<PersistedHistoryEntry>>(&raw) {
                    for mut entry in entries {
                        // Reject tampered history entries with non-UUID task IDs (prevents temp_dir traversal)
                        if Uuid::parse_str(&entry.state.task_id).is_err() {
                            continue;
                        }
                        // Any task that was active when app closed becomes cancelled
                        if matches!(
                            entry.state.status.as_str(),
                            "queued" | "downloading" | "remuxing"
                        ) {
                            entry.state.status = "cancelled".to_string();
                            entry.state.speed_text = "--".to_string();
                            entry.state.eta_text = "--".to_string();
                        }
                        entry.state.can_retry = entry.item.is_some();
                        let id = entry.state.task_id.clone();
                        order_vec.push(id.clone());
                        tasks_map.insert(id.clone(), entry.state);
                        if let Some(item) = entry.item {
                            items_map.insert(id, item);
                        }
                    }
                }
            }
        }

        Self {
            limiter: Arc::new(ConcurrencyLimiter::new(initial_concurrency)),
            tasks: Arc::new(RwLock::new(tasks_map)),
            task_order: Arc::new(RwLock::new(order_vec)),
            items: Arc::new(RwLock::new(items_map)),
            cancels: Arc::new(RwLock::new(HashMap::new())),
            progress_meta: Arc::new(RwLock::new(HashMap::new())),
            host_limiters: Arc::new(Mutex::new(HashMap::new())),
            ffmpeg_shim_cache: Arc::new(Mutex::new(None)),
            filename_lock: Arc::new(Mutex::new(())),
            history_lock: Arc::new(Mutex::new(())),
            history_path,
        }
    }

    async fn get_host_semaphore(&self, host_key: &str) -> Arc<Semaphore> {
        let mut map = self.host_limiters.lock().await;
        map.entry(host_key.to_ascii_lowercase())
            .or_insert_with(|| Arc::new(Semaphore::new(MAX_PER_HOST_CONCURRENCY)))
            .clone()
    }

    async fn prepare_ffmpeg_dir_cached(
        &self,
        app: &AppHandle,
        ffmpeg_path: &Path,
    ) -> Result<PathBuf, String> {
        {
            let cache = self.ffmpeg_shim_cache.lock().await;
            if let Some((cached_src, cached_dir)) = cache.as_ref() {
                if cached_src == ffmpeg_path && cached_dir.join("ffmpeg.exe").is_file() {
                    return Ok(cached_dir.clone());
                }
            }
        }

        let staged = prepare_ffmpeg_dir_async(app, ffmpeg_path.to_path_buf()).await?;
        let mut cache = self.ffmpeg_shim_cache.lock().await;
        *cache = Some((ffmpeg_path.to_path_buf(), staged.clone()));
        Ok(staged)
    }

    async fn persist_history(&self) {
        let Some(ref path) = self.history_path else {
            return;
        };
        let _guard = self.history_lock.lock().await;

        let entries: Vec<PersistedHistoryEntry> = {
            let order = self.task_order.read().await;
            let tasks = self.tasks.read().await;
            let items = self.items.read().await;

            let mut list: Vec<PersistedHistoryEntry> = order
                .iter()
                .filter_map(|id| {
                    let state = tasks.get(id)?.clone();
                    if matches!(state.status.as_str(), "completed" | "cancelled" | "error") {
                        Some(PersistedHistoryEntry {
                            state,
                            item: items.get(id).cloned(),
                        })
                    } else {
                        None
                    }
                })
                .collect();

            if list.len() > 100 {
                let drain_count = list.len() - 100;
                list.drain(0..drain_count);
            }
            list
        };

        if let Some(parent) = path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        if let Ok(json) = serde_json::to_string_pretty(&entries) {
            let tmp = path.with_extension(format!("json.{}.tmp", Uuid::new_v4()));
            if tokio::fs::write(&tmp, json).await.is_ok() {
                if tokio::fs::rename(&tmp, path).await.is_err() {
                    let _ = tokio::fs::remove_file(path).await;
                    if tokio::fs::rename(&tmp, path).await.is_err() {
                        let _ = tokio::fs::remove_file(&tmp).await;
                    }
                }
            }
        }
    }

    pub async fn has_active_tasks(&self) -> bool {
        let tasks = self.tasks.read().await;
        tasks
            .values()
            .any(|t| matches!(t.status.as_str(), "queued" | "downloading" | "remuxing"))
    }

    /// Best-effort synchronous kill of any active child process trees during `RunEvent::Exit`.
    pub fn kill_all_active_pids_sync(&self) {
        if let Ok(cancels) = self.cancels.try_read() {
            for handle in cancels.values() {
                handle.cancelled.store(true, Ordering::SeqCst);
                handle.notify.notify_waiters();
                if let Ok(pid_guard) = handle.pid.try_lock() {
                    if let Some(pid) = *pid_guard {
                        kill_process_tree_sync(pid);
                    }
                }
            }
        }
    }

    /// Cancels all active tasks, terminates their process trees, and sweeps staging dirs for clean exit.
    pub async fn shutdown_all(&self, app: &AppHandle, output_dir: Option<&Path>) {
        let _ = self.cancel_all(app).await;
        // Brief grace period for taskkill handles to release before sweeping staging folders
        tokio::time::sleep(Duration::from_millis(250)).await;
        let out_owned = output_dir.map(|p| p.to_path_buf());
        let _ = tokio::task::spawn_blocking(move || {
            sweep_stale_job_dirs(out_owned.as_deref());
        })
        .await;
    }

    pub async fn list_tasks(&self) -> Vec<DownloadTaskState> {
        let order = self.task_order.read().await;
        let tasks = self.tasks.read().await;
        order
            .iter()
            .rev()
            .filter_map(|id| tasks.get(id).cloned())
            .collect()
    }

    pub async fn clear_finished(&self) -> Vec<DownloadTaskState> {
        let remaining = {
            let mut order = self.task_order.write().await;
            let mut tasks = self.tasks.write().await;
            let mut items = self.items.write().await;
            let mut cancels = self.cancels.write().await;
            let mut pmeta = self.progress_meta.write().await;

            let to_remove: Vec<String> = order
                .iter()
                .filter(|id| {
                    tasks
                        .get(*id)
                        .map(|t| matches!(t.status.as_str(), "completed" | "cancelled" | "error"))
                        .unwrap_or(true)
                })
                .cloned()
                .collect();

            for id in &to_remove {
                tasks.remove(id);
                items.remove(id);
                cancels.remove(id);
                pmeta.remove(id);
            }
            order.retain(|id| !to_remove.contains(id));

            order
                .iter()
                .rev()
                .filter_map(|id| tasks.get(id).cloned())
                .collect()
        };

        self.persist_history().await;
        remaining
    }

    pub async fn cancel_task(&self, app: &AppHandle, task_id: &str) -> Result<(), String> {
        if Uuid::parse_str(task_id).is_err() {
            return Err("Invalid task ID.".to_string());
        }
        {
            let tasks = self.tasks.read().await;
            if !tasks.contains_key(task_id) {
                return Err("Task not found.".to_string());
            }
        }

        let handle = {
            let cancels = self.cancels.read().await;
            cancels.get(task_id).map(|h| {
                (
                    h.cancelled.clone(),
                    h.notify.clone(),
                    h.pid.clone(),
                )
            })
        };

        if let Some((cancelled, notify, pid_lock)) = handle {
            cancelled.store(true, Ordering::SeqCst);
            notify.notify_waiters();

            let pid_opt = { *pid_lock.lock().await };
            if let Some(pid) = pid_opt {
                kill_process_tree(pid).await;
            }
        }

        self.update_and_emit(app, task_id, |t| {
            if !matches!(t.status.as_str(), "completed" | "error") {
                t.status = "cancelled".to_string();
                t.speed_text = "--".to_string();
                t.eta_text = "--".to_string();
            }
        })
        .await;
        self.persist_history().await;

        Ok(())
    }

    pub async fn cancel_all(&self, app: &AppHandle) -> Result<(), String> {
        let active_ids: Vec<String> = {
            let tasks = self.tasks.read().await;
            tasks
                .values()
                .filter(|t| matches!(t.status.as_str(), "queued" | "downloading" | "remuxing"))
                .map(|t| t.task_id.clone())
                .collect()
        };

        for id in active_ids {
            let _ = self.cancel_task(app, &id).await;
        }
        Ok(())
    }

    pub async fn enqueue_batch(
        self: &Arc<Self>,
        app: AppHandle,
        items: Vec<DownloadSelectionItem>,
        settings: AppSettings,
    ) -> Result<Vec<DownloadTaskState>, String> {
        if items.is_empty() {
            return Err("No formats selected for download.".to_string());
        }

        let yt_dlp = resolve_sidecar_path(&app, "yt-dlp")
            .ok_or_else(|| "yt-dlp.exe sidecar not found.".to_string())?;
        let ffmpeg = resolve_sidecar_path(&app, "ffmpeg")
            .ok_or_else(|| "ffmpeg.exe sidecar not found.".to_string())?;

        // Validate every item's URL and format/subtitle arguments before touching disk
        for item in &items {
            let (plat, clean_url, ref_opt) = validate_download_item_url(item)?;
            if matches!(plat, "javguru" | "sulasok") && ref_opt.is_some() {
                verify_embed_host_is_public(&clean_url).await?;
            }
            if item.kind == "subtitle" {
                if let Some(ref lang) = item.sub_lang {
                    validate_sub_lang(lang)?;
                }
            } else {
                validate_format_id(&item.format_id)?;
                if let Some(ref audio_id) = item.paired_audio_id {
                    validate_format_id(audio_id)?;
                }
            }
        }

        let trimmed_out = settings.output_dir.trim();
        if trimmed_out.is_empty() {
            return Err("Output directory is not configured.".to_string());
        }
        let output_dir = PathBuf::from(trimmed_out);
        tokio::fs::create_dir_all(&output_dir)
            .await
            .map_err(|e| format!("Failed to create output directory: {e}"))?;

        // Preflight disk-space check before spawning downloads (Q2, Q7)
        check_disk_space_preflight(&output_dir, &items)?;

        // Ensure yt-dlp always sees a real `ffmpeg.exe` filename in --ffmpeg-location (cached + non-blocking)
        let ffmpeg_location = self.prepare_ffmpeg_dir_cached(&app, &ffmpeg).await?;

        let mut created_states: Vec<DownloadTaskState> = Vec::with_capacity(items.len());

        for item in items {
            let task_id = Uuid::new_v4().to_string();
            let policy_tag = match item.kind.as_str() {
                "video" if item.is_progressive => "DIRECT".to_string(),
                "video" => "REMUX -c copy".to_string(),
                "audio" => "RAW AUDIO".to_string(),
                "subtitle" => "RAW SUB".to_string(),
                _ => "DIRECT".to_string(),
            };

            let created_at_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);

            let state = DownloadTaskState {
                task_id: task_id.clone(),
                title: item.title.clone(),
                platform: item.platform.clone(),
                kind: item.kind.clone(),
                label: item.label.clone(),
                policy_tag,
                status: "queued".to_string(),
                progress: 0.0,
                downloaded_bytes: 0,
                total_bytes: item.estimated_bytes,
                speed_text: "--".to_string(),
                eta_text: "--".to_string(),
                output_path: None,
                error: None,
                created_at_ms,
                can_retry: true,
            };

            let cancel_handle = TaskCancelHandle {
                cancelled: Arc::new(AtomicBool::new(false)),
                notify: Arc::new(Notify::new()),
                pid: Arc::new(Mutex::new(None)),
            };

            let is_dash_two_leg = item.kind == "video"
                && !item.is_progressive
                && item.paired_audio_id.is_some();

            let cancelled_flag = cancel_handle.cancelled.clone();
            let cancel_notify = cancel_handle.notify.clone();
            let pid_slot = cancel_handle.pid.clone();

            {
                let mut tasks = self.tasks.write().await;
                tasks.insert(task_id.clone(), state.clone());
            }
            {
                let mut order = self.task_order.write().await;
                order.push(task_id.clone());
            }
            {
                let mut items_map = self.items.write().await;
                items_map.insert(task_id.clone(), item.clone());
            }
            {
                let mut cancels = self.cancels.write().await;
                cancels.insert(task_id.clone(), cancel_handle);
            }
            {
                let mut pmeta = self.progress_meta.write().await;
                pmeta.insert(
                    task_id.clone(),
                    Arc::new(TaskProgressMeta {
                        is_dash_two_leg,
                        leg: AtomicU8::new(0),
                        last_raw_pct: Mutex::new(0.0),
                        prior_leg_bytes: AtomicU64::new(0),
                        current_leg_max_bytes: AtomicU64::new(0),
                    }),
                );
            }

            let _ = app.emit("download-progress", &state);
            created_states.push(state);

            let manager = Arc::clone(self);
            let app_clone = app.clone();
            let yt_dlp_clone = yt_dlp.clone();
            let ffmpeg_dir_clone = ffmpeg_location.clone();
            let settings_clone = settings.clone();
            let output_dir_clone = output_dir.clone();

            tokio::spawn(async move {
                manager
                    .run_single_task(
                        app_clone,
                        task_id,
                        item,
                        yt_dlp_clone,
                        ffmpeg_dir_clone,
                        output_dir_clone,
                        settings_clone,
                        cancelled_flag,
                        cancel_notify,
                        pid_slot,
                    )
                    .await;
            });
        }

        Ok(created_states)
    }

    /// Retries a previously errored or cancelled task in-place without re-analyzing the URL.
    pub async fn retry_task(
        self: &Arc<Self>,
        app: AppHandle,
        task_id: String,
        settings: AppSettings,
    ) -> Result<DownloadTaskState, String> {
        if Uuid::parse_str(&task_id).is_err() {
            return Err("Invalid task ID.".to_string());
        }

        // Guard against retrying an active or already-completed task
        {
            let tasks = self.tasks.read().await;
            let state = tasks
                .get(&task_id)
                .ok_or_else(|| "Task not found.".to_string())?;
            if !matches!(state.status.as_str(), "error" | "cancelled") {
                return Err(format!(
                    "Cannot retry task while status is '{}'.",
                    state.status
                ));
            }
        }

        let item = {
            let items = self.items.read().await;
            items
                .get(&task_id)
                .cloned()
                .ok_or_else(|| "Original download metadata unavailable for retry.".to_string())?
        };
        let (retry_plat, retry_url, retry_ref) = validate_download_item_url(&item)?;
        if matches!(retry_plat, "javguru" | "sulasok") && retry_ref.is_some() {
            verify_embed_host_is_public(&retry_url).await?;
        }
        if item.kind == "subtitle" {
            if let Some(ref lang) = item.sub_lang {
                validate_sub_lang(lang)?;
            }
        } else {
            validate_format_id(&item.format_id)?;
            if let Some(ref audio_id) = item.paired_audio_id {
                validate_format_id(audio_id)?;
            }
        }

        let yt_dlp = resolve_sidecar_path(&app, "yt-dlp")
            .ok_or_else(|| "yt-dlp.exe sidecar not found.".to_string())?;
        let ffmpeg = resolve_sidecar_path(&app, "ffmpeg")
            .ok_or_else(|| "ffmpeg.exe sidecar not found.".to_string())?;

        let trimmed_out = settings.output_dir.trim();
        if trimmed_out.is_empty() {
            return Err("Output directory is not configured.".to_string());
        }
        let output_dir = PathBuf::from(trimmed_out);
        tokio::fs::create_dir_all(&output_dir)
            .await
            .map_err(|e| format!("Failed to create output directory: {e}"))?;

        check_disk_space_preflight(&output_dir, std::slice::from_ref(&item))?;
        let ffmpeg_location = self.prepare_ffmpeg_dir_cached(&app, &ffmpeg).await?;

        let cancel_handle = TaskCancelHandle {
            cancelled: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(Notify::new()),
            pid: Arc::new(Mutex::new(None)),
        };
        let cancelled_flag = cancel_handle.cancelled.clone();
        let cancel_notify = cancel_handle.notify.clone();
        let pid_slot = cancel_handle.pid.clone();

        let is_dash_two_leg =
            item.kind == "video" && !item.is_progressive && item.paired_audio_id.is_some();

        {
            let mut cancels = self.cancels.write().await;
            cancels.insert(task_id.clone(), cancel_handle);
        }
        {
            let mut pmeta = self.progress_meta.write().await;
            pmeta.insert(
                task_id.clone(),
                Arc::new(TaskProgressMeta {
                    is_dash_two_leg,
                    leg: AtomicU8::new(0),
                    last_raw_pct: Mutex::new(0.0),
                    prior_leg_bytes: AtomicU64::new(0),
                    current_leg_max_bytes: AtomicU64::new(0),
                }),
            );
        }

        self.update_and_emit(&app, &task_id, |t| {
            t.status = "queued".to_string();
            t.progress = 0.0;
            t.downloaded_bytes = 0;
            t.total_bytes = item.estimated_bytes;
            t.speed_text = "--".to_string();
            t.eta_text = "--".to_string();
            t.output_path = None;
            t.error = None;
            t.can_retry = true;
        })
        .await;

        let snapshot = {
            let tasks = self.tasks.read().await;
            tasks
                .get(&task_id)
                .cloned()
                .ok_or_else(|| "Task not found.".to_string())?
        };

        let manager = Arc::clone(self);
        tokio::spawn(async move {
            manager
                .run_single_task(
                    app,
                    task_id,
                    item,
                    yt_dlp,
                    ffmpeg_location,
                    output_dir,
                    settings,
                    cancelled_flag,
                    cancel_notify,
                    pid_slot,
                )
                .await;
        });

        Ok(snapshot)
    }

    async fn cleanup_task_maps(&self, task_id: &str) {
        self.cancels.write().await.remove(task_id);
        self.progress_meta.write().await.remove(task_id);
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_single_task(
        self: Arc<Self>,
        app: AppHandle,
        task_id: String,
        item: DownloadSelectionItem,
        yt_dlp: PathBuf,
        ffmpeg_dir: PathBuf,
        output_dir: PathBuf,
        settings: AppSettings,
        cancelled: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
        pid_slot: Arc<Mutex<Option<u32>>>,
    ) {
        if Uuid::parse_str(&task_id).is_err() {
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "error".to_string();
                t.error = Some("Invalid task ID.".to_string());
            })
            .await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }

        // Validate URL upfront so per-host pacing strictly keys on server-validated platform (never untrusted IPC `item.platform`)
        let (validated_platform, validated_url, validated_referer) =
            match validate_download_item_url(&item) {
                Ok(v) => v,
                Err(e) => {
                    self.update_and_emit(&app, &task_id, |t| {
                        t.status = "error".to_string();
                        t.error = Some(e);
                    })
                    .await;
                    self.cleanup_task_maps(&task_id).await;
                    self.persist_history().await;
                    return;
                }
            };
        if validated_platform == "javguru" && validated_referer.is_some() {
            if let Err(e) = verify_embed_host_is_public(&validated_url).await {
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "error".to_string();
                    t.error = Some(e);
                })
                .await;
                self.cleanup_task_maps(&task_id).await;
                self.persist_history().await;
                return;
            }
        }

        // 1) Acquire per-host permit first (if Safe Host Pacing ON) so one site never starves global slots
        let _host_permit = if settings.safe_host_pacing {
            let host_sem = self.get_host_semaphore(validated_platform).await;
            let permit = tokio::select! {
                _ = cancel_notify.notified() => {
                    self.update_and_emit(&app, &task_id, |t| {
                        t.status = "cancelled".to_string();
                    }).await;
                    self.cleanup_task_maps(&task_id).await;
                    self.persist_history().await;
                    return;
                }
                res = host_sem.acquire_owned() => {
                    match res {
                        Ok(p) => p,
                        Err(_) => {
                            self.update_and_emit(&app, &task_id, |t| {
                                t.status = "error".to_string();
                                t.error = Some("Host concurrency semaphore closed.".to_string());
                            }).await;
                            self.cleanup_task_maps(&task_id).await;
                            self.persist_history().await;
                            return;
                        }
                    }
                }
            };
            Some(permit)
        } else {
            None
        };

        // 2) Wait for global Tokio semaphore permit, aborting immediately if cancelled while queued
        let _permit = tokio::select! {
            _ = cancel_notify.notified() => {
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "cancelled".to_string();
                }).await;
                self.cleanup_task_maps(&task_id).await;
                self.persist_history().await;
                return;
            }
            res = self.limiter.acquire_owned() => {
                match res {
                    Ok(p) => p,
                    Err(e) => {
                        self.update_and_emit(&app, &task_id, |t| {
                            t.status = "error".to_string();
                            t.error = Some(e);
                        }).await;
                        self.cleanup_task_maps(&task_id).await;
                        self.persist_history().await;
                        return;
                    }
                }
            }
        };

        if cancelled.load(Ordering::SeqCst) {
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "cancelled".to_string();
            })
            .await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }

        // Stage inside hidden `<output_dir>/.clipperino-tmp/job-<task_id>/` so remux + final move are same-drive atomic renames (Q2, Q7)
        let staging_root = output_dir.join(STAGING_DIR_NAME);
        if let Err(e) = tokio::fs::create_dir_all(&staging_root).await {
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "error".to_string();
                t.error = Some(format!("Failed to create staging dir: {e}"));
            })
            .await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }
        win_fs::set_hidden_attribute(&staging_root);

        let temp_dir = staging_root.join(format!("job-{task_id}"));
        if let Err(e) = tokio::fs::create_dir_all(&temp_dir).await {
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "error".to_string();
                t.error = Some(format!("Failed to create isolated temp dir: {e}"));
            })
            .await;
            try_remove_empty_staging_root(&output_dir).await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }

        self.update_and_emit(&app, &task_id, |t| {
            t.status = "downloading".to_string();
        })
        .await;

        let download_args = match build_download_args(
            &item,
            &validated_url,
            &temp_dir,
            &ffmpeg_dir,
            &settings,
        ) {
            Ok(a) => a,
            Err(e) => {
                remove_dir_with_retry(&temp_dir).await;
                try_remove_empty_staging_root(&output_dir).await;
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "error".to_string();
                    t.error = Some(e);
                })
                .await;
                self.cleanup_task_maps(&task_id).await;
                self.persist_history().await;
                return;
            }
        };

        let mut cmd = hidden_command(&yt_dlp);
        cmd.args(download_args);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                remove_dir_with_retry(&temp_dir).await;
                try_remove_empty_staging_root(&output_dir).await;
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "error".to_string();
                    t.error = Some(format!("Failed to launch yt-dlp: {e}"));
                })
                .await;
                self.cleanup_task_maps(&task_id).await;
                self.persist_history().await;
                return;
            }
        };

        let child_pid = child.id();
        if let Some(pid) = child_pid {
            let mut slot = pid_slot.lock().await;
            *slot = Some(pid);
            // Check race condition if cancelled right as child spawned
            if cancelled.load(Ordering::SeqCst) {
                drop(slot);
                kill_process_tree(pid).await;
            }
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let err_lines: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(12)));
        let last_activity_ms = Arc::new(AtomicU64::new(now_millis()));
        let remux_started_ms = Arc::new(AtomicU64::new(0));
        let watchdog_reason: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let max_size_bytes: Option<u64> = if settings.max_file_size_gb > 0 {
            Some((settings.max_file_size_gb as u64).saturating_mul(1024 * 1024 * 1024))
        } else {
            None
        };
        let max_size_gb = settings.max_file_size_gb;

        let manager_out = Arc::clone(&self);
        let app_out = app.clone();
        let task_id_out = task_id.clone();
        let activity_out = last_activity_ms.clone();
        let remux_out = remux_started_ms.clone();
        let reason_out = watchdog_reason.clone();
        let stdout_task = tokio::spawn(async move {
            if let Some(out) = stdout {
                let mut reader = BufReader::new(out);
                while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_OUTPUT_LINE_BYTES).await
                {
                    activity_out.store(now_millis(), Ordering::Relaxed);
                    if line.contains("[Merger] Merging formats into") {
                        remux_out.compare_exchange(
                            0,
                            now_millis(),
                            Ordering::SeqCst,
                            Ordering::Relaxed,
                        ).ok();
                    }
                    let exceeded = manager_out
                        .handle_output_line(&app_out, &task_id_out, &line, max_size_bytes)
                        .await;
                    if exceeded {
                        let mut r = reason_out.lock().await;
                        if r.is_none() {
                            *r = Some(format!(
                                "Exceeded max file size cap ({max_size_gb} GB). Adjust limit in Settings."
                            ));
                        }
                        drop(r);
                        if let Some(pid) = child_pid {
                            kill_process_tree(pid).await;
                        }
                        break;
                    }
                }
            }
        });

        let manager_err = Arc::clone(&self);
        let app_err = app.clone();
        let task_id_err = task_id.clone();
        let err_lines_clone = err_lines.clone();
        let activity_err = last_activity_ms.clone();
        let remux_err = remux_started_ms.clone();
        let reason_err = watchdog_reason.clone();
        let stderr_task = tokio::spawn(async move {
            if let Some(err) = stderr {
                let mut reader = BufReader::new(err);
                while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_OUTPUT_LINE_BYTES).await
                {
                    activity_err.store(now_millis(), Ordering::Relaxed);
                    if line.contains("CLIPPERINO_PROG|") || line.contains("[Merger]") {
                        if line.contains("[Merger] Merging formats into") {
                            remux_err.compare_exchange(
                                0,
                                now_millis(),
                                Ordering::SeqCst,
                                Ordering::Relaxed,
                            ).ok();
                        }
                        let exceeded = manager_err
                            .handle_output_line(&app_err, &task_id_err, &line, max_size_bytes)
                            .await;
                        if exceeded {
                            let mut r = reason_err.lock().await;
                            if r.is_none() {
                                *r = Some(format!(
                                    "Exceeded max file size cap ({max_size_gb} GB). Adjust limit in Settings."
                                ));
                            }
                            drop(r);
                            if let Some(pid) = child_pid {
                                kill_process_tree(pid).await;
                            }
                            break;
                        }
                    } else if !line.trim().is_empty() {
                        // Ring buffer keeps the newest 12 stderr lines so final ERROR: is never truncated
                        let mut buf = err_lines_clone.lock().await;
                        if buf.len() >= 12 {
                            buf.pop_front();
                        }
                        buf.push_back(line);
                    }
                }
            }
        });

        // 90s zero-progress stall watchdog & 10-minute remux ceiling (Q3, Q8)
        let activity_wd = last_activity_ms.clone();
        let remux_wd = remux_started_ms.clone();
        let reason_wd = watchdog_reason.clone();
        let cancelled_wd = cancelled.clone();
        let watchdog_task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            interval.tick().await;
            loop {
                interval.tick().await;
                if cancelled_wd.load(Ordering::SeqCst) {
                    break;
                }
                let now = now_millis();
                let remux_start = remux_wd.load(Ordering::Relaxed);
                if remux_start > 0 {
                    if now.saturating_sub(remux_start) >= REMUX_MAX_DURATION_MS {
                        let mut r = reason_wd.lock().await;
                        if r.is_none() {
                            *r = Some(
                                "Remux timed out after 10 minutes. Click Retry to try again."
                                    .to_string(),
                            );
                        }
                        drop(r);
                        if let Some(pid) = child_pid {
                            kill_process_tree(pid).await;
                        }
                        break;
                    }
                } else {
                    let last = activity_wd.load(Ordering::Relaxed);
                    if now.saturating_sub(last) >= DOWNLOAD_STALL_TIMEOUT_MS {
                        let mut r = reason_wd.lock().await;
                        if r.is_none() {
                            *r = Some("Stalled — no data for 90s.".to_string());
                        }
                        drop(r);
                        if let Some(pid) = child_pid {
                            kill_process_tree(pid).await;
                        }
                        break;
                    }
                }
            }
        });

        let exit_status = child.wait().await;
        watchdog_task.abort();
        let _ = stdout_task.await;
        let _ = stderr_task.await;

        {
            let mut slot = pid_slot.lock().await;
            *slot = None;
        }

        if cancelled.load(Ordering::SeqCst) {
            remove_dir_with_retry(&temp_dir).await;
            try_remove_empty_staging_root(&output_dir).await;
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "cancelled".to_string();
                t.speed_text = "--".to_string();
                t.eta_text = "--".to_string();
            })
            .await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }

        if let Some(reason) = watchdog_reason.lock().await.clone() {
            remove_dir_with_retry(&temp_dir).await;
            try_remove_empty_staging_root(&output_dir).await;
            self.update_and_emit(&app, &task_id, |t| {
                t.status = "error".to_string();
                t.speed_text = "--".to_string();
                t.eta_text = "--".to_string();
                t.error = Some(reason);
                t.can_retry = true;
            })
            .await;
            self.cleanup_task_maps(&task_id).await;
            self.persist_history().await;
            return;
        }

        match exit_status {
            Ok(status) if status.success() => {
                match self
                    .finalize_output_file(&temp_dir, &output_dir, &item)
                    .await
                {
                    Ok((final_path, final_size)) => {
                        remove_dir_with_retry(&temp_dir).await;
                        try_remove_empty_staging_root(&output_dir).await;
                        self.update_and_emit(&app, &task_id, |t| {
                            t.status = "completed".to_string();
                            t.progress = 100.0;
                            t.downloaded_bytes = final_size;
                            t.total_bytes = Some(final_size);
                            t.speed_text = "--".to_string();
                            t.eta_text = "00:00".to_string();
                            t.output_path = Some(final_path.to_string_lossy().to_string());
                        })
                        .await;
                    }
                    Err(e) => {
                        remove_dir_with_retry(&temp_dir).await;
                        try_remove_empty_staging_root(&output_dir).await;
                        self.update_and_emit(&app, &task_id, |t| {
                            t.status = "error".to_string();
                            t.error = Some(e);
                        })
                        .await;
                    }
                }
            }
            Ok(status) => {
                remove_dir_with_retry(&temp_dir).await;
                try_remove_empty_staging_root(&output_dir).await;
                let errs = err_lines.lock().await;
                let raw_msg = if errs.is_empty() {
                    format!("Process exited with code {:?}", status.code())
                } else {
                    errs.iter().cloned().collect::<Vec<_>>().join(" | ")
                };
                let msg = if raw_msg.contains("HTTP Error 429")
                    || raw_msg.contains("Too Many Requests")
                {
                    format!(
                        "{raw_msg} — Rate-limited (HTTP 429). Wait a few minutes, keep Safe Host Pacing ON, or reduce concurrency."
                    )
                } else {
                    raw_msg
                };
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "error".to_string();
                    t.speed_text = "--".to_string();
                    t.eta_text = "--".to_string();
                    t.error = Some(msg);
                })
                .await;
            }
            Err(e) => {
                remove_dir_with_retry(&temp_dir).await;
                try_remove_empty_staging_root(&output_dir).await;
                self.update_and_emit(&app, &task_id, |t| {
                    t.status = "error".to_string();
                    t.error = Some(format!("Process wait failed: {e}"));
                })
                .await;
            }
        }
        self.cleanup_task_maps(&task_id).await;
        self.persist_history().await;
    }

    /// Parses a stdout/stderr progress line and updates task state.
    /// Returns `true` if `downloaded_bytes` exceeded `max_size_bytes`.
    async fn handle_output_line(
        &self,
        app: &AppHandle,
        task_id: &str,
        line: &str,
        max_size_bytes: Option<u64>,
    ) -> bool {
        if let Some(parsed) = parse_progress_line(line) {
            // Compute smooth monotonic progress and cumulative byte total across two-leg DASH downloads
            let meta_opt = { self.progress_meta.read().await.get(task_id).cloned() };
            let (weighted_percent, cumulative_bytes) = if let Some(meta) = meta_opt {
                let mut prev = meta.last_raw_pct.lock().await;
                let prev_leg = meta.leg.load(Ordering::SeqCst);
                let mut leg = prev_leg;
                let out = compute_weighted_progress(
                    meta.is_dash_two_leg,
                    &mut leg,
                    &mut prev,
                    &parsed.status,
                    parsed.raw_percent,
                );
                if leg != prev_leg {
                    let finished_leg = meta.current_leg_max_bytes.swap(0, Ordering::SeqCst);
                    meta.prior_leg_bytes.fetch_add(finished_leg, Ordering::SeqCst);
                    meta.leg.store(leg, Ordering::SeqCst);
                }
                let cum = if let Some(dl) = parsed.downloaded {
                    let cur_max = meta.current_leg_max_bytes.fetch_max(dl, Ordering::SeqCst).max(dl);
                    Some(meta.prior_leg_bytes.load(Ordering::SeqCst).saturating_add(cur_max))
                } else {
                    None
                };
                (out, cum)
            } else {
                (parsed.raw_percent.map(|p| p.clamp(0.0, 99.5)), parsed.downloaded)
            };

            if let (Some(limit), Some(dl)) = (max_size_bytes, cumulative_bytes) {
                if dl > limit {
                    return true;
                }
            }

            self.update_and_emit(app, task_id, |t| {
                if t.status == "cancelled" {
                    return;
                }
                if parsed.status == "downloading" {
                    t.status = "downloading".to_string();
                }
                if let Some(p) = weighted_percent {
                    if p >= t.progress {
                        t.progress = p;
                    }
                }
                if let Some(d) = parsed.downloaded {
                    t.downloaded_bytes = d;
                }
                if let Some(tot) = parsed.total {
                    t.total_bytes = Some(tot);
                }
                t.speed_text = parsed.speed;
                t.eta_text = parsed.eta;
            })
            .await;
            return false;
        }

        if line.contains("[Merger] Merging formats into") {
            self.update_and_emit(app, task_id, |t| {
                if t.status != "cancelled" {
                    t.status = "remuxing".to_string();
                    t.progress = 99.0;
                    t.speed_text = "COPY".to_string();
                    t.eta_text = "REMUX".to_string();
                }
            })
            .await;
        }
        false
    }

    /// Finds the finalized payload inside the isolated temp dir, allocates a collision-free
    /// filename under lock, and moves it safely into the user's output directory.
    pub async fn finalize_output_file(
        &self,
        temp_dir: &Path,
        output_dir: &Path,
        item: &DownloadSelectionItem,
    ) -> Result<(PathBuf, u64), String> {
        let mut candidates: Vec<(PathBuf, u64)> = Vec::new();
        let mut entries = tokio::fs::read_dir(temp_dir)
            .await
            .map_err(|e| format!("Failed to scan task temp dir: {e}"))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|e| format!("Failed reading task staging directory: {e}"))?
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name.ends_with(".part") || name.ends_with(".ytdl") || name.ends_with(".temp") {
                continue;
            }
            let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
            candidates.push((path, size));
        }

        if candidates.is_empty() {
            return Err("Download completed but no output file was produced.".to_string());
        }

        // Pick largest finalized artifact (or exact subtitle file)
        candidates.sort_by(|a, b| b.1.cmp(&a.1));
        let (src_path, file_size) = candidates.remove(0);

        let raw_ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
            .unwrap_or(&item.target_ext);
        let actual_ext = sanitize_media_extension(raw_ext);

        let safe_title = sanitize_filename(&item.title, 110);
        let safe_label = sanitize_filename(&item.label, 40);
        let base_stem = if safe_label.is_empty() {
            safe_title
        } else {
            format!("{safe_title} [{safe_label}]")
        };

        // Hold filename lock so simultaneous finishing downloads never collide
        let _guard = self.filename_lock.lock().await;
        let dest_path = allocate_unique_path(output_dir, &base_stem, &actual_ext);
        ensure_contained_dest(output_dir, &dest_path)?;

        // Same-drive atomic rename; fallback stages into sibling temp file + atomic swap + cleanup on error
        if tokio::fs::rename(&src_path, &dest_path).await.is_err() {
            let tmp_dest = output_dir.join(format!(".clipperino-{}.part.tmp", Uuid::new_v4()));
            if let Err(e) = tokio::fs::copy(&src_path, &tmp_dest).await {
                let _ = tokio::fs::remove_file(&tmp_dest).await;
                return Err(format!("Failed to move file to destination: {e}"));
            }
            if let Err(e) = tokio::fs::rename(&tmp_dest, &dest_path).await {
                let _ = tokio::fs::remove_file(&tmp_dest).await;
                return Err(format!("Failed to finalize destination file: {e}"));
            }
            let _ = tokio::fs::remove_file(&src_path).await;
        }

        Ok((dest_path, file_size))
    }

    async fn update_and_emit<F>(&self, app: &AppHandle, task_id: &str, updater: F)
    where
        F: FnOnce(&mut DownloadTaskState),
    {
        let snapshot = {
            let mut tasks = self.tasks.write().await;
            if let Some(t) = tasks.get_mut(task_id) {
                updater(t);
                Some(t.clone())
            } else {
                None
            }
        };

        if let Some(state) = snapshot {
            let _ = app.emit("download-progress", &state);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedProgress {
    pub status: String,
    pub raw_percent: Option<f64>,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub speed: String,
    pub eta: String,
}

/// Pure parser for Clipperino's structured `yt-dlp --progress-template` line.
pub fn parse_progress_line(line: &str) -> Option<ParsedProgress> {
    let payload = line.strip_prefix("CLIPPERINO_PROG|")?;
    let parts: Vec<&str> = payload.split('|').collect();
    if parts.len() < 7 {
        return None;
    }
    let status = parts[0].trim().to_string();
    let percent_raw = parts[1].trim().trim_end_matches('%').trim();
    let raw_percent = percent_raw.parse::<f64>().ok();
    let downloaded = parts[2].trim().parse::<u64>().ok();
    let total = parts[3]
        .trim()
        .parse::<u64>()
        .ok()
        .or_else(|| parts[4].trim().parse::<u64>().ok());
    let speed = clean_metric(parts[5]);
    let eta = clean_metric(parts[6]);
    Some(ParsedProgress {
        status,
        raw_percent,
        downloaded,
        total,
        speed,
        eta,
    })
}

/// Computes weighted monotonic percentage for two-leg DASH downloads (`0..82%` video, `82..98%` audio).
pub fn compute_weighted_progress(
    is_dash_two_leg: bool,
    leg: &mut u8,
    last_raw_pct: &mut f64,
    status_str: &str,
    raw_percent: Option<f64>,
) -> Option<f64> {
    let p = raw_percent?;
    if !is_dash_two_leg {
        return Some(p.clamp(0.0, 99.5));
    }
    if *leg == 0 && (status_str == "finished" || (*last_raw_pct > 85.0 && p < 15.0)) {
        *leg = 1;
    }
    *last_raw_pct = p;
    if *leg == 0 {
        Some((p.clamp(0.0, 100.0) * 0.82).min(82.0))
    } else {
        Some((82.0 + p.clamp(0.0, 100.0) * 0.16).min(98.0))
    }
}

fn clean_metric(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "NA" || trimmed == "Unknown" || trimmed == "N/A" {
        "--".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Validates a download item's target URL and optional referer.
/// Standard platforms must match `validate_media_url` directly; `jav.guru` resolved
/// embeds must carry a validated `jav.guru` referer AND a safe public HTTPS embed URL.
pub fn validate_download_item_url(
    item: &DownloadSelectionItem,
) -> Result<(&'static str, String, Option<String>), String> {
    if item.platform == "javguru" || item.platform == "sulasok" {
        if let Some(ref raw_ref) = item.referer {
            let (ref_plat, clean_ref) = validate_media_url(raw_ref)?;
            if ref_plat != item.platform {
                return Err(format!("Invalid {} referer URL.", item.platform));
            }
            let clean_embed = validate_resolved_embed_url(&item.url)?;
            return Ok((ref_plat, clean_embed, Some(clean_ref)));
        }
    }
    let (plat, clean_url) = validate_media_url(&item.url)?;
    Ok((plat, clean_url, None))
}

/// Builds the exact discrete argv array passed to `yt-dlp` for a download task.
/// Enforces strict no-reencode rules, argument allowlists, and `--` before the URL.
pub fn build_download_args(
    item: &DownloadSelectionItem,
    validated_url: &str,
    temp_dir: &Path,
    ffmpeg_dir: &Path,
    settings: &AppSettings,
) -> Result<Vec<String>, String> {
    build_download_args_with_node(
        item,
        validated_url,
        temp_dir,
        ffmpeg_dir,
        settings,
        has_node_runtime(),
    )
}

pub(crate) fn build_download_args_with_node(
    item: &DownloadSelectionItem,
    validated_url: &str,
    temp_dir: &Path,
    ffmpeg_dir: &Path,
    settings: &AppSettings,
    node_available: bool,
) -> Result<Vec<String>, String> {
    let (_, clean_url, clean_referer) =
        if (item.platform == "javguru" || item.platform == "sulasok") && item.referer.is_some() {
        let mut check_item = item.clone();
        check_item.url = validated_url.to_string();
        validate_download_item_url(&check_item)?
    } else {
        let (plat, u) = validate_media_url(validated_url)?;
        (plat, u, None)
    };

    let mut args: Vec<String> = vec![
        "--ignore-config".to_string(),
        "-4".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
    ];
    if node_available {
        args.push("--js-runtimes".to_string());
        args.push("node".to_string());
    }
    if let Some(ref_url) = clean_referer {
        args.push("--referer".to_string());
        args.push(ref_url);
    }
    args.extend([
        "--newline".to_string(),
        "--no-playlist".to_string(),
        "--playlist-items".to_string(),
        "1".to_string(),
        "--no-warnings".to_string(),
        "--no-mtime".to_string(),
        "--progress".to_string(),
        "--progress-template".to_string(),
        "download:CLIPPERINO_PROG|%(progress.status)s|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress._speed_str)s|%(progress._eta_str)s".to_string(),
        "-P".to_string(),
        format!("temp:{}", temp_dir.display()),
        "-P".to_string(),
        format!("home:{}", temp_dir.display()),
        "-o".to_string(),
        "payload.%(ext)s".to_string(),
        "--ffmpeg-location".to_string(),
        ffmpeg_dir.to_string_lossy().to_string(),
    ]);

    let limit_rate = crate::settings::sanitize_speed_limit(&settings.speed_limit);
    if !limit_rate.is_empty() {
        args.push("--limit-rate".to_string());
        args.push(limit_rate);
    }

    if settings.max_file_size_gb > 0 {
        args.push("--max-filesize".to_string());
        args.push(format!("{}G", settings.max_file_size_gb.min(256)));
    }

    let cookies = cookie_args(settings);
    if !cookies.is_empty() {
        args.push("--sleep-requests".to_string());
        args.push("1".to_string());
    }
    args.extend(cookies);

    match item.kind.as_str() {
        "video" => {
            let vid_id = validate_format_id(&item.format_id)?;
            if item.is_progressive || item.paired_audio_id.is_none() {
                args.push("-f".to_string());
                args.push(vid_id.to_string());
            } else {
                let audio_id = match item.paired_audio_id.as_deref() {
                    Some(a) => validate_format_id(a)?,
                    None => "bestaudio",
                };
                args.push("-f".to_string());
                args.push(format!("{vid_id}+{audio_id}"));
                let container = match item.target_ext.as_str() {
                    "mp4" | "webm" | "mkv" => item.target_ext.as_str(),
                    _ => "mkv",
                };
                args.push("--merge-output-format".to_string());
                args.push(container.to_string());
                args.push("--postprocessor-args".to_string());
                args.push("Merger+ffmpeg:-c copy".to_string());
            }
        }
        "audio" => {
            let aud_id = validate_format_id(&item.format_id)?;
            args.push("-f".to_string());
            args.push(aud_id.to_string());
        }
        "subtitle" => {
            args.push("--skip-download".to_string());
            if item.sub_is_auto {
                args.push("--write-auto-subs".to_string());
            } else {
                args.push("--write-subs".to_string());
            }
            if let Some(lang) = &item.sub_lang {
                let valid_lang = validate_sub_lang(lang)?;
                args.push("--sub-langs".to_string());
                args.push(valid_lang.to_string());
            }
            let sub_fmt = if item.target_ext == "srt" {
                "srt/vtt/best"
            } else {
                "vtt/srt/best"
            };
            args.push("--sub-format".to_string());
            args.push(sub_fmt.to_string());
        }
        _ => {
            let fmt_id = validate_format_id(&item.format_id)?;
            args.push("-f".to_string());
            args.push(fmt_id.to_string());
        }
    }

    args.push("--".to_string());
    args.push(clean_url);
    Ok(args)
}

/// Validates a yt-dlp format selector ID (rejects leading `-` and unexpected chars).
pub fn validate_format_id(id: &str) -> Result<&str, String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    {
        return Err(format!("Invalid format ID: {id}"));
    }
    Ok(trimmed)
}

/// Validates a yt-dlp subtitle language code (rejects leading `-` and unexpected chars).
pub fn validate_sub_lang(lang: &str) -> Result<&str, String> {
    let trimmed = lang.trim();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(format!("Invalid subtitle language code: {lang}"));
    }
    Ok(trimmed)
}

/// Enforces a strict safe media/subtitle extension allowlist, blocking path traversal
/// and executable extensions (`.exe`, `.bat`, `.cmd`, `.ps1`, `.lnk`, `.scr`, `.hta`).
pub fn sanitize_media_extension(raw: &str) -> String {
    let lower = raw.trim().trim_start_matches('.').to_ascii_lowercase();
    match lower.as_str() {
        "mp4" | "webm" | "mkv" | "m4a" | "opus" | "ogg" | "mp3" | "aac" | "flac" | "wav"
        | "mov" | "vtt" | "srt" | "ass" => lower,
        _ => "bin".to_string(),
    }
}

/// Verifies that the finalized output file path stays strictly inside `output_dir`.
pub fn ensure_contained_dest(output_dir: &Path, dest: &Path) -> Result<(), String> {
    if dest.parent() != Some(output_dir) {
        return Err("Refusing to write outside the configured output directory.".to_string());
    }
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid output filename.".to_string())?;
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("Refusing unsafe output filename.".to_string());
    }
    Ok(())
}

/// Ensures yt-dlp receives a directory containing literally named `ffmpeg.exe`,
/// staged inside the app's own local data dir under a content-hashed subdirectory
/// via streaming SHA-256 on Tokio's blocking pool (no `%TEMP%` fallback, no RAM spike).
async fn prepare_ffmpeg_dir_async(
    app: &AppHandle,
    ffmpeg_path: PathBuf,
) -> Result<PathBuf, String> {
    if ffmpeg_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("ffmpeg.exe"))
        .unwrap_or(false)
    {
        if let Some(parent) = ffmpeg_path.parent() {
            return Ok(parent.to_path_buf());
        }
    }

    let base_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| format!("Failed to resolve app local data dir for ffmpeg shim: {e}"))?;

    tokio::task::spawn_blocking(move || {
        let src_hash = sha256_file_hex(&ffmpeg_path)?;
        let hash_prefix = &src_hash[..src_hash.len().min(12)];
        let helper_dir = base_dir.join("ffmpeg-shim").join(hash_prefix);
        std::fs::create_dir_all(&helper_dir)
            .map_err(|e| format!("Failed to create ffmpeg shim dir: {e}"))?;
        let target = helper_dir.join("ffmpeg.exe");

        let already_valid = target.is_file()
            && sha256_file_hex(&target)
                .map(|dst_h| dst_h == src_hash)
                .unwrap_or(false);

        if !already_valid {
            let tmp_target = helper_dir.join(format!("ffmpeg-{}.tmp", Uuid::new_v4()));
            if std::fs::hard_link(&ffmpeg_path, &tmp_target).is_err() {
                if let Err(e) = std::fs::copy(&ffmpeg_path, &tmp_target) {
                    let _ = std::fs::remove_file(&tmp_target);
                    return Err(format!("Failed to stage ffmpeg.exe sidecar: {e}"));
                }
            }
            if let Err(e) = std::fs::rename(&tmp_target, &target) {
                let _ = std::fs::remove_file(&tmp_target);
                if !target.is_file() {
                    return Err(format!("Failed to finalize ffmpeg.exe shim: {e}"));
                }
            }
        }

        Ok(helper_dir)
    })
    .await
    .map_err(|e| format!("FFmpeg shim worker panicked: {e}"))?
}

pub fn sanitize_filename(input: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_chars));
    let mut prev_space = false;

    for ch in input.chars() {
        let forbidden = matches!(
            ch,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1F'
        );
        let mapped = if forbidden { ' ' } else { ch };
        if mapped.is_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
        if out.chars().count() >= max_chars {
            break;
        }
    }

    let mut trimmed = out.trim().trim_end_matches('.').trim().to_string();
    while trimmed.contains("..") {
        trimmed = trimmed.replace("..", ".");
    }
    let trimmed = trimmed.trim().trim_matches('.').trim().to_string();
    if trimmed.is_empty() {
        return "clipperino_media".to_string();
    }

    let upper = trimmed.to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if reserved.contains(&upper.as_str()) {
        format!("_{trimmed}")
    } else {
        trimmed
    }
}

pub fn allocate_unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    let mut counter = 1u32;
    loop {
        let candidate = dir.join(format!("{stem} ({counter}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_windows_forbidden_chars() {
        assert_eq!(
            sanitize_filename("Video: A/B*C? <Test> | \"Quote\"...", 100),
            "Video A B C Test Quote"
        );
        assert_eq!(sanitize_filename("CON", 100), "_CON");
    }

    #[test]
    fn allocates_collision_free_names() {
        let tmp = std::env::temp_dir().join(format!("clipperino-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let p1 = allocate_unique_path(&tmp, "clip", "mp4");
        assert!(p1.ends_with("clip.mp4"));
        std::fs::write(&p1, b"test").unwrap();

        let p2 = allocate_unique_path(&tmp, "clip", "mp4");
        assert!(p2.ends_with("clip (1).mp4"));
        std::fs::write(&p2, b"test").unwrap();

        let p3 = allocate_unique_path(&tmp, "clip", "mp4");
        assert!(p3.ends_with("clip (2).mp4"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_format_id_and_sub_lang_injection() {
        assert!(validate_format_id("137").is_ok());
        assert!(validate_format_id("137+140").is_ok());
        assert!(validate_format_id("hls-1080p_60").is_ok());
        assert!(validate_format_id("--exec=calc").is_err());
        assert!(validate_format_id("-f").is_err());
        assert!(validate_format_id("137;calc").is_err());

        assert!(validate_sub_lang("en").is_ok());
        assert!(validate_sub_lang("en-US").is_ok());
        assert!(validate_sub_lang("--exec").is_err());
        assert!(validate_sub_lang("en/../../evil").is_err());
    }

    #[test]
    fn rejects_traversal_and_executable_extensions() {
        assert_eq!(sanitize_media_extension("mp4"), "mp4");
        assert_eq!(sanitize_media_extension(".WEBM"), "webm");
        assert_eq!(sanitize_media_extension("vtt"), "vtt");
        assert_eq!(sanitize_media_extension("exe"), "bin");
        assert_eq!(sanitize_media_extension("bat"), "bin");
        assert_eq!(sanitize_media_extension("ps1"), "bin");
        assert_eq!(sanitize_media_extension("lnk"), "bin");
        assert_eq!(sanitize_media_extension(r"..\..\Startup\evil.bat"), "bin");
    }

    #[test]
    fn enforces_destination_containment() {
        let out = Path::new(r"C:\Users\test\Downloads\Clipperino");
        assert!(ensure_contained_dest(out, &out.join("safe [1080p].mp4")).is_ok());
        assert!(ensure_contained_dest(out, &out.join(r"..\escaped.mp4")).is_err());
        assert!(ensure_contained_dest(out, Path::new(r"C:\Windows\evil.exe")).is_err());
    }

    #[test]
    fn skips_non_uuid_history_task_ids() {
        let tmp = std::env::temp_dir().join(format!("clipperino-hist-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let hist_file = tmp.join("history.json");
        let valid_id = Uuid::new_v4().to_string();
        let payload = serde_json::json!([
            {
                "state": {
                    "taskId": "../../evil",
                    "title": "Tampered",
                    "platform": "youtube",
                    "kind": "video",
                    "label": "1080p",
                    "policyTag": "DIRECT",
                    "status": "error",
                    "progress": 0.0,
                    "downloadedBytes": 0,
                    "totalBytes": null,
                    "speedText": "--",
                    "etaText": "--",
                    "outputPath": null,
                    "error": null,
                    "createdAtMs": 0,
                    "canRetry": false
                },
                "item": null
            },
            {
                "state": {
                    "taskId": valid_id,
                    "title": "Valid",
                    "platform": "youtube",
                    "kind": "video",
                    "label": "1080p",
                    "policyTag": "DIRECT",
                    "status": "completed",
                    "progress": 100.0,
                    "downloadedBytes": 10,
                    "totalBytes": 10,
                    "speedText": "--",
                    "etaText": "00:00",
                    "outputPath": null,
                    "error": null,
                    "createdAtMs": 1,
                    "canRetry": false
                },
                "item": null
            }
        ]);
        std::fs::write(&hist_file, serde_json::to_string(&payload).unwrap()).unwrap();

        let mgr = DownloadManager::new(4, Some(hist_file));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let loaded = rt.block_on(mgr.list_tasks());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].task_id, valid_id);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn parses_progress_and_computes_weighted_dash_legs() {
        let p = parse_progress_line(
            "CLIPPERINO_PROG|downloading| 50.0%|5000|10000|NA|2.5MiB/s|00:04",
        )
        .unwrap();
        assert_eq!(p.status, "downloading");
        assert_eq!(p.raw_percent, Some(50.0));
        assert_eq!(p.downloaded, Some(5000));
        assert_eq!(p.total, Some(10000));
        assert_eq!(p.speed, "2.5MiB/s");
        assert_eq!(p.eta, "00:04");

        // Two-leg DASH: video 0..82%, audio 82..98%
        let mut leg = 0u8;
        let mut prev = 0.0f64;
        let v_mid = compute_weighted_progress(true, &mut leg, &mut prev, "downloading", Some(50.0));
        assert_eq!(leg, 0);
        assert!((v_mid.unwrap() - 41.0).abs() < 0.01);

        let v_hi = compute_weighted_progress(true, &mut leg, &mut prev, "downloading", Some(95.0));
        assert_eq!(leg, 0);
        assert!((v_hi.unwrap() - 77.9).abs() < 0.01);

        // Transition to audio leg when percentage resets from >85% to <15%
        let a_start = compute_weighted_progress(true, &mut leg, &mut prev, "downloading", Some(5.0));
        assert_eq!(leg, 1);
        assert!((a_start.unwrap() - 82.8).abs() < 0.01);

        let a_end = compute_weighted_progress(true, &mut leg, &mut prev, "downloading", Some(100.0));
        assert!((a_end.unwrap() - 98.0).abs() < 0.01);

        // Non-DASH caps at 99.5%
        let prog = compute_weighted_progress(false, &mut leg, &mut prev, "downloading", Some(100.0));
        assert_eq!(prog, Some(99.5));
    }

    #[test]
    fn computes_disk_preflight_requirements() {
        let known_item = DownloadSelectionItem {
            kind: "video".to_string(),
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_string(),
            referer: None,
            title: "Clip".to_string(),
            platform: "youtube".to_string(),
            format_id: "137".to_string(),
            paired_audio_id: Some("140".to_string()),
            is_progressive: false,
            target_ext: "mp4".to_string(),
            sub_lang: None,
            sub_is_auto: false,
            label: "1080p".to_string(),
            estimated_bytes: Some(1_000_000_000),
        };
        assert_eq!(
            required_free_space_bytes(&[known_item.clone()]),
            2_000_000_000 + DISK_HEADROOM_BYTES
        );

        let mut unknown_item = known_item;
        unknown_item.estimated_bytes = None;
        assert_eq!(
            required_free_space_bytes(&[unknown_item]),
            UNKNOWN_SIZE_MIN_FREE_BYTES
        );
    }

    #[test]
    fn sweeps_stale_job_dirs_and_removes_empty_staging_root() {
        let out_dir = std::env::temp_dir().join(format!("clipperino-sweep-{}", Uuid::new_v4()));
        let staging = out_dir.join(STAGING_DIR_NAME);
        let stale_job = staging.join(format!("job-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&stale_job).unwrap();
        std::fs::write(stale_job.join("partial.part"), b"data").unwrap();

        let removed = sweep_stale_job_dirs(Some(&out_dir));
        assert!(removed >= 1);
        assert!(!stale_job.exists());
        assert!(!staging.exists());

        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[tokio::test]
    async fn reads_bounded_lines_without_overflow() {
        let huge = format!("{}\nnext-line\n", "A".repeat(200));
        let mut cursor = BufReader::new(huge.as_bytes());
        let first = read_bounded_line(&mut cursor, 32).await.unwrap().unwrap();
        assert_eq!(first.len(), 32);
        let second = read_bounded_line(&mut cursor, 32).await.unwrap().unwrap();
        assert_eq!(second, "next-line");
        assert!(read_bounded_line(&mut cursor, 32).await.unwrap().is_none());
    }

    #[test]
    fn build_download_args_includes_max_filesize_and_cookie_sleep() {
        use crate::models::CookieMode;
        let item = DownloadSelectionItem {
            kind: "audio".to_string(),
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".to_string(),
            referer: None,
            title: "Track".to_string(),
            platform: "youtube".to_string(),
            format_id: "140".to_string(),
            paired_audio_id: None,
            is_progressive: true,
            target_ext: "m4a".to_string(),
            sub_lang: None,
            sub_is_auto: false,
            label: "128k AAC".to_string(),
            estimated_bytes: Some(2_000_000),
        };
        let mut settings = AppSettings::default();
        settings.max_file_size_gb = 4;
        settings.cookie_mode = CookieMode::Browser;
        let args = build_download_args_with_node(
            &item,
            &item.url,
            Path::new("tmp"),
            Path::new("ff"),
            &settings,
            true,
        )
        .unwrap();
        assert!(args.windows(2).any(|w| w == ["--max-filesize", "4G"]));
        assert!(args.windows(2).any(|w| w == ["--sleep-requests", "1"]));
        assert!(args.windows(2).any(|w| w == ["--js-runtimes", "node"]));

        // Missing cookie file must NOT trigger --sleep-requests 1; absent node omits --js-runtimes
        settings.max_file_size_gb = 0;
        settings.cookie_mode = CookieMode::File;
        settings.cookie_file_path = "C:\\nonexistent\\cookies.txt".to_string();
        let args_unlimited = build_download_args_with_node(
            &item,
            &item.url,
            Path::new("tmp"),
            Path::new("ff"),
            &settings,
            false,
        )
        .unwrap();
        assert!(!args_unlimited.iter().any(|a| a == "--max-filesize"));
        assert!(!args_unlimited.iter().any(|a| a == "--sleep-requests"));
        assert!(!args_unlimited.iter().any(|a| a == "--js-runtimes"));
    }
}
