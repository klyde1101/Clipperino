export type CookieMode = "none" | "browser" | "file";
export type CookieBrowser = "firefox" | "edge" | "chrome" | "brave";
export type ThemeMode = "dark" | "light";

export interface KeyboardShortcuts {
  openSettings: string;
  toggleTheme: string;
  focusUrl: string;
  pasteAndAnalyze: string;
  startDownload: string;
}

export interface AppSettings {
  outputDir: string;
  maxConcurrency: number;
  speedLimit: string;
  cookieMode: CookieMode;
  cookieBrowser: CookieBrowser;
  cookieFilePath: string;
  autoDetectClipboard: boolean;
  theme: ThemeMode;
  colorPreset: string;
  customAccent: string;
  customCanvas: string;
  customSurface: string;
  shortcuts: KeyboardShortcuts;
  autoCheckUpdates: boolean;
  autoInstallUpdates: boolean;
  maxFileSizeGb: number;
  safeHostPacing: boolean;
}

export interface YtDlpUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  updated: boolean;
  message: string;
}

export type AppUpdateStatus =
  | "idle"
  | "checking"
  | "available"
  | "downloading"
  | "up-to-date"
  | "error";

export interface AppUpdateState {
  status: AppUpdateStatus;
  version: string | null;
  notes: string | null;
  progress: number;
  message: string;
}

export interface SidecarStatus {
  ytDlpReady: boolean;
  ytDlpPath: string;
  ytDlpVersion: string;
  ffmpegReady: boolean;
  ffmpegPath: string;
  ffmpegVersion: string;
}

export interface VideoFormatOption {
  id: string;
  formatId: string;
  pairedAudioId: string | null;
  resolution: string;
  width: number | null;
  height: number | null;
  fps: number | null;
  ext: string;
  vcodec: string;
  acodec: string | null;
  isProgressive: boolean;
  filesizeBytes: number | null;
  tbrKbps: number | null;
  note: string;
  label: string;
}

export interface AudioFormatOption {
  id: string;
  formatId: string;
  ext: string;
  acodec: string;
  abrKbps: number | null;
  asrHz: number | null;
  filesizeBytes: number | null;
  language: string | null;
  label: string;
}

export interface SubtitleOption {
  id: string;
  langCode: string;
  langName: string;
  ext: string;
  isAuto: boolean;
  label: string;
}

export interface MediaAnalysis {
  url: string;
  webpageUrl: string;
  referer?: string | null;
  platform: string;
  title: string;
  uploader: string;
  durationSec: number | null;
  thumbnail: string | null;
  uploadDate: string | null;
  viewCount: number | null;
  videoFormats: VideoFormatOption[];
  audioFormats: AudioFormatOption[];
  subtitleTracks: SubtitleOption[];
}

export interface DownloadSelectionItem {
  kind: "video" | "audio" | "subtitle";
  url: string;
  referer?: string | null;
  title: string;
  platform: string;
  formatId: string;
  pairedAudioId: string | null;
  isProgressive: boolean;
  targetExt: string;
  subLang: string | null;
  subIsAuto: boolean;
  label: string;
  estimatedBytes: number | null;
}

export type TaskStatus =
  | "queued"
  | "downloading"
  | "remuxing"
  | "completed"
  | "cancelled"
  | "error";

export interface DownloadTaskState {
  taskId: string;
  title: string;
  platform: string;
  kind: "video" | "audio" | "subtitle";
  label: string;
  policyTag: string;
  status: TaskStatus;
  progress: number;
  downloadedBytes: number;
  totalBytes: number | null;
  speedText: string;
  etaText: string;
  outputPath: string | null;
  error: string | null;
  createdAtMs: number;
  canRetry?: boolean;
}
