use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CookieMode {
    None,
    Browser,
    File,
}

impl Default for CookieMode {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CookieBrowser {
    Firefox,
    Edge,
    Chrome,
    Brave,
}

impl Default for CookieBrowser {
    fn default() -> Self {
        Self::Firefox
    }
}

impl CookieBrowser {
    pub fn as_yt_dlp_arg(&self) -> &'static str {
        match self {
            Self::Firefox => "firefox",
            Self::Edge => "edge",
            Self::Chrome => "chrome",
            Self::Brave => "brave",
        }
    }
}

fn default_color_preset() -> String {
    "swiss-vermilion".to_string()
}

fn default_custom_accent() -> String {
    "#FF4522".to_string()
}

fn default_custom_canvas() -> String {
    "#0E0E0E".to_string()
}

fn default_custom_surface() -> String {
    "#171717".to_string()
}

fn default_true() -> bool {
    true
}

fn default_max_file_size_gb() -> u32 {
    8
}

fn default_shortcut_open_settings() -> String {
    "Ctrl+,".to_string()
}

fn default_shortcut_toggle_theme() -> String {
    "Ctrl+Shift+T".to_string()
}

fn default_shortcut_focus_url() -> String {
    "Ctrl+L".to_string()
}

fn default_shortcut_paste_analyze() -> String {
    "Ctrl+Shift+V".to_string()
}

fn default_shortcut_start_download() -> String {
    "Ctrl+Enter".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardShortcuts {
    #[serde(default = "default_shortcut_open_settings")]
    pub open_settings: String,
    #[serde(default = "default_shortcut_toggle_theme")]
    pub toggle_theme: String,
    #[serde(default = "default_shortcut_focus_url")]
    pub focus_url: String,
    #[serde(default = "default_shortcut_paste_analyze")]
    pub paste_and_analyze: String,
    #[serde(default = "default_shortcut_start_download")]
    pub start_download: String,
}

impl Default for KeyboardShortcuts {
    fn default() -> Self {
        Self {
            open_settings: default_shortcut_open_settings(),
            toggle_theme: default_shortcut_toggle_theme(),
            focus_url: default_shortcut_focus_url(),
            paste_and_analyze: default_shortcut_paste_analyze(),
            start_download: default_shortcut_start_download(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub output_dir: String,
    pub max_concurrency: usize,
    #[serde(default)]
    pub speed_limit: String,
    pub cookie_mode: CookieMode,
    pub cookie_browser: CookieBrowser,
    pub cookie_file_path: String,
    pub auto_detect_clipboard: bool,
    pub theme: String,
    #[serde(default = "default_color_preset")]
    pub color_preset: String,
    #[serde(default = "default_custom_accent")]
    pub custom_accent: String,
    #[serde(default = "default_custom_canvas")]
    pub custom_canvas: String,
    #[serde(default = "default_custom_surface")]
    pub custom_surface: String,
    #[serde(default)]
    pub shortcuts: KeyboardShortcuts,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub auto_install_updates: bool,
    #[serde(default = "default_max_file_size_gb")]
    pub max_file_size_gb: u32,
    #[serde(default = "default_true")]
    pub safe_host_pacing: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            output_dir: String::new(),
            max_concurrency: 4,
            speed_limit: String::new(),
            cookie_mode: CookieMode::None,
            cookie_browser: CookieBrowser::Firefox,
            cookie_file_path: String::new(),
            auto_detect_clipboard: true,
            theme: "dark".to_string(),
            color_preset: default_color_preset(),
            custom_accent: default_custom_accent(),
            custom_canvas: default_custom_canvas(),
            custom_surface: default_custom_surface(),
            shortcuts: KeyboardShortcuts::default(),
            auto_check_updates: true,
            auto_install_updates: false,
            max_file_size_gb: default_max_file_size_gb(),
            safe_host_pacing: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub updated: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarStatus {
    pub yt_dlp_ready: bool,
    pub yt_dlp_path: String,
    pub yt_dlp_version: String,
    pub ffmpeg_ready: bool,
    pub ffmpeg_path: String,
    pub ffmpeg_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoFormatOption {
    pub id: String,
    pub format_id: String,
    pub paired_audio_id: Option<String>,
    pub resolution: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub ext: String,
    pub vcodec: String,
    pub acodec: Option<String>,
    pub is_progressive: bool,
    pub filesize_bytes: Option<u64>,
    pub tbr_kbps: Option<f64>,
    pub note: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioFormatOption {
    pub id: String,
    pub format_id: String,
    pub ext: String,
    pub acodec: String,
    pub abr_kbps: Option<f64>,
    pub asr_hz: Option<u32>,
    pub filesize_bytes: Option<u64>,
    pub language: Option<String>,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleOption {
    pub id: String,
    pub lang_code: String,
    pub lang_name: String,
    pub ext: String,
    pub is_auto: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaAnalysis {
    pub url: String,
    pub webpage_url: String,
    #[serde(default)]
    pub referer: Option<String>,
    pub platform: String,
    pub title: String,
    pub uploader: String,
    pub duration_sec: Option<f64>,
    pub thumbnail: Option<String>,
    pub upload_date: Option<String>,
    pub view_count: Option<u64>,
    pub video_formats: Vec<VideoFormatOption>,
    pub audio_formats: Vec<AudioFormatOption>,
    pub subtitle_tracks: Vec<SubtitleOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSelectionItem {
    pub kind: String, // "video" | "audio" | "subtitle"
    pub url: String,
    #[serde(default)]
    pub referer: Option<String>,
    pub title: String,
    pub platform: String,
    pub format_id: String,
    pub paired_audio_id: Option<String>,
    pub is_progressive: bool,
    pub target_ext: String,
    pub sub_lang: Option<String>,
    pub sub_is_auto: bool,
    pub label: String,
    pub estimated_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTaskState {
    pub task_id: String,
    pub title: String,
    pub platform: String,
    pub kind: String,
    pub label: String,
    pub policy_tag: String,
    pub status: String, // "queued" | "downloading" | "remuxing" | "completed" | "cancelled" | "error"
    pub progress: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_text: String,
    pub eta_text: String,
    pub output_path: Option<String>,
    pub error: Option<String>,
    pub created_at_ms: u64,
    #[serde(default)]
    pub can_retry: bool,
}
