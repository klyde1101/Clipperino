import { useEffect, useState } from "react";
import {
  X,
  FolderOpen,
  FileText,
  RefreshCw,
  Palette,
  RotateCcw,
  DownloadCloud,
  Keyboard,
  Loader2,
} from "lucide-react";
import type {
  AppSettings,
  AppUpdateState,
  CookieBrowser,
  CookieMode,
  KeyboardShortcuts,
  SidecarStatus,
  YtDlpUpdateInfo,
} from "../types";
import { THEME_PRESETS, getPresetBaseColors } from "../lib/themes";
import { DEFAULT_SHORTCUTS, eventToShortcut } from "../lib/shortcuts";

interface SettingsDrawerProps {
  open: boolean;
  settings: AppSettings;
  sidecars: SidecarStatus | null;
  ytDlpUpdate: YtDlpUpdateInfo | null;
  ytDlpBusy: boolean;
  appUpdate: AppUpdateState;
  appVersion: string;
  onClose: () => void;
  onSave: (next: AppSettings) => void;
  onPickOutputDir: () => void;
  onPickCookieFile: () => void;
  onRefreshSidecars: () => void;
  onCheckYtDlpUpdate: () => void;
  onUpdateYtDlp: () => void;
  onCheckAppUpdate: () => void;
  onInstallAppUpdate: () => void;
}

const BROWSERS: { value: CookieBrowser; label: string }[] = [
  { value: "firefox", label: "FIREFOX" },
  { value: "edge", label: "EDGE" },
  { value: "chrome", label: "CHROME" },
  { value: "brave", label: "BRAVE" },
];

const SPEED_STOPS: { value: string; label: string; kbps: number }[] = [
  { value: "100K", label: "100 KB/s", kbps: 100 },
  { value: "250K", label: "250 KB/s", kbps: 250 },
  { value: "500K", label: "500 KB/s", kbps: 500 },
  { value: "750K", label: "750 KB/s", kbps: 750 },
  { value: "1M", label: "1 MB/s", kbps: 1024 },
  { value: "1.5M", label: "1.5 MB/s", kbps: 1536 },
  { value: "2M", label: "2 MB/s", kbps: 2048 },
  { value: "3M", label: "3 MB/s", kbps: 3072 },
  { value: "4M", label: "4 MB/s", kbps: 4096 },
  { value: "5M", label: "5 MB/s", kbps: 5120 },
  { value: "7.5M", label: "7.5 MB/s", kbps: 7680 },
  { value: "10M", label: "10 MB/s", kbps: 10240 },
  { value: "15M", label: "15 MB/s", kbps: 15360 },
  { value: "20M", label: "20 MB/s", kbps: 20480 },
  { value: "25M", label: "25 MB/s", kbps: 25600 },
  { value: "35M", label: "35 MB/s", kbps: 35840 },
  { value: "50M", label: "50 MB/s", kbps: 51200 },
  { value: "75M", label: "75 MB/s", kbps: 76800 },
  { value: "100M", label: "100 MB/s", kbps: 102400 },
  { value: "", label: "UNLIMITED", kbps: Number.POSITIVE_INFINITY },
];

const SPEED_PRESETS: { value: string; label: string }[] = [
  { value: "500K", label: "500 KB/s" },
  { value: "1M", label: "1 MB/s" },
  { value: "2M", label: "2 MB/s" },
  { value: "5M", label: "5 MB/s" },
  { value: "10M", label: "10 MB/s" },
  { value: "25M", label: "25 MB/s" },
  { value: "", label: "MAX" },
];

function parseRateToKbps(rate: string): number {
  const clean = rate.trim().toUpperCase();
  if (!clean) return Number.POSITIVE_INFINITY;
  const unit = clean.slice(-1);
  const num = parseFloat(clean);
  if (Number.isNaN(num) || num <= 0) return Number.POSITIVE_INFINITY;
  if (unit === "G") return num * 1024 * 1024;
  if (unit === "M") return num * 1024;
  return num;
}

function speedLimitToSliderIndex(rate: string): number {
  const upper = (rate || "").trim().toUpperCase();
  const exact = SPEED_STOPS.findIndex((s) => s.value === upper);
  if (exact !== -1) return exact;

  const kbps = parseRateToKbps(upper);
  if (!Number.isFinite(kbps)) return SPEED_STOPS.length - 1;

  let closestIdx = 0;
  let minDiff = Number.POSITIVE_INFINITY;
  for (let i = 0; i < SPEED_STOPS.length - 1; i++) {
    const diff = Math.abs(SPEED_STOPS[i].kbps - kbps);
    if (diff < minDiff) {
      minDiff = diff;
      closestIdx = i;
    }
  }
  return closestIdx;
}

const MAX_FILE_SIZE_OPTIONS: { value: number; label: string }[] = [
  { value: 2, label: "2 GB" },
  { value: 4, label: "4 GB" },
  { value: 8, label: "8 GB" },
  { value: 16, label: "16 GB" },
  { value: 32, label: "32 GB" },
  { value: 0, label: "MAX" },
];

const SHORTCUT_FIELDS: { key: keyof KeyboardShortcuts; label: string }[] = [
  { key: "openSettings", label: "OPEN SETTINGS" },
  { key: "toggleTheme", label: "TOGGLE LIGHT / DARK" },
  { key: "focusUrl", label: "FOCUS URL INPUT" },
  { key: "pasteAndAnalyze", label: "PASTE & ANALYZE" },
  { key: "startDownload", label: "DOWNLOAD SELECTED" },
];

export function SettingsDrawer({
  open,
  settings,
  sidecars,
  ytDlpUpdate,
  ytDlpBusy,
  appUpdate,
  appVersion,
  onClose,
  onSave,
  onPickOutputDir,
  onPickCookieFile,
  onRefreshSidecars,
  onCheckYtDlpUpdate,
  onUpdateYtDlp,
  onCheckAppUpdate,
  onInstallAppUpdate,
}: SettingsDrawerProps) {
  const [recordingKey, setRecordingKey] = useState<
    keyof KeyboardShortcuts | null
  >(null);

  useEffect(() => {
    if (!recordingKey) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingKey(null);
        return;
      }
      const combo = eventToShortcut(e);
      if (!combo) return;
      onSave({
        ...settings,
        shortcuts: {
          ...DEFAULT_SHORTCUTS,
          ...settings.shortcuts,
          [recordingKey]: combo,
        },
      });
      setRecordingKey(null);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onSave, recordingKey, settings]);

  useEffect(() => {
    if (!open) setRecordingKey(null);
  }, [open]);

  if (!open) return null;

  const update = (patch: Partial<AppSettings>) => {
    onSave({ ...settings, ...patch });
  };

  const sliderIndex = speedLimitToSliderIndex(settings.speedLimit);
  const sliderPct = (sliderIndex / (SPEED_STOPS.length - 1)) * 100;
  const currentSpeedLabel =
    SPEED_STOPS[sliderIndex]?.label ??
    (settings.speedLimit ? `${settings.speedLimit}/s` : "UNLIMITED");

  const handleSelectCustomTheme = () => {
    if (settings.colorPreset === "custom") return;
    const base = getPresetBaseColors(settings.colorPreset, settings.theme);
    update({
      colorPreset: "custom",
      customAccent: base.accent,
      customCanvas: base.canvas,
      customSurface: base.surface,
    });
  };

  const handleResetCustomTheme = () => {
    const base = getPresetBaseColors("swiss-vermilion", settings.theme);
    update({
      colorPreset: "custom",
      customAccent: base.accent,
      customCanvas: base.canvas,
      customSurface: base.surface,
    });
  };

  return (
    <div className="fixed inset-0 z-50 flex justify-end">
      {/* Backdrop */}
      <div
        className="flex-1 bg-black/55"
        onClick={onClose}
        aria-hidden="true"
      />

      {/* Swiss Slide-Over Panel */}
      <aside
        className="w-full max-w-md h-full border-l flex flex-col overflow-hidden"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-strong)",
        }}
      >
        {/* Header */}
        <div
          className="h-12 px-4 border-b flex items-center justify-between shrink-0"
          style={{ borderColor: "var(--border-hairline)" }}
        >
          <div className="flex items-center gap-2">
            <span
              className="w-2.5 h-2.5"
              style={{ backgroundColor: "var(--accent)" }}
            />
            <h2 className="font-semibold text-xs tracking-[0.14em] uppercase">
              SYSTEM SETTINGS
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="w-8 h-8 flex items-center justify-center border rounded-[2px] cursor-pointer"
            style={{
              borderColor: "var(--border-hairline)",
              backgroundColor: "var(--bg-canvas)",
            }}
            aria-label="Close settings"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Content */}
        <div
          className="flex-1 overflow-y-auto divide-y"
          style={{ borderColor: "var(--border-hairline)" }}
        >
          {/* 01 Output Directory */}
          <div className="p-4 space-y-2.5">
            <SectionLabel index="01" title="DESTINATION DIRECTORY" />
            <div className="flex gap-2">
              <input
                type="text"
                readOnly
                value={settings.outputDir}
                className="flex-1 h-9 px-2.5 border rounded-[2px] font-mono-tabular text-xs outline-none truncate"
                style={{
                  borderColor: "var(--border-hairline)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-primary)",
                }}
              />
              <button
                type="button"
                onClick={onPickOutputDir}
                className="h-9 px-3 border rounded-[2px] font-mono-tabular text-[0.74rem] uppercase flex items-center gap-1.5 cursor-pointer shrink-0 hover:opacity-85"
                style={{
                  borderColor: "var(--border-strong)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-primary)",
                }}
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>BROWSE</span>
              </button>
            </div>
            <p
              className="text-[0.74rem]"
              style={{ color: "var(--text-muted)" }}
            >
              Each task stages inside hidden <code className="font-mono-tabular">.clipperino-tmp</code> on this drive for atomic same-drive remux and move.
            </p>
          </div>

          {/* 02 Tokio Semaphore Concurrency (1–8) */}
          <div className="p-4 space-y-3">
            <div className="flex items-center justify-between">
              <SectionLabel index="02" title="CONCURRENT DOWNLOADS" />
              <span
                className="font-mono-tabular text-xs font-bold"
                style={{ color: "var(--accent)" }}
              >
                {settings.maxConcurrency} THREADS
              </span>
            </div>
            <div className="grid grid-cols-8 gap-1">
              {[1, 2, 3, 4, 5, 6, 7, 8].map((n) => {
                const active = settings.maxConcurrency === n;
                return (
                  <button
                    key={n}
                    type="button"
                    onClick={() => update({ maxConcurrency: n })}
                    className="h-9 border rounded-[2px] font-mono-tabular text-xs font-semibold cursor-pointer transition-colors"
                    style={{
                      borderColor: active
                        ? "var(--accent)"
                        : "var(--border-hairline)",
                      backgroundColor: active
                        ? "var(--accent)"
                        : "var(--bg-canvas)",
                      color: active ? "var(--accent-fg)" : "var(--text-primary)",
                    }}
                  >
                    {n}
                  </button>
                );
              })}
            </div>
            <p
              className="text-[0.74rem]"
              style={{ color: "var(--text-muted)" }}
            >
              Controlled dynamically via Tokio Semaphore (default 4, range 1–8).
            </p>

            {/* Safe Host Pacing Toggle (Q5, Q9) */}
            <div
              className="pt-2.5 border-t flex items-center justify-between gap-2"
              style={{ borderColor: "var(--border-hairline)" }}
            >
              <div>
                <div className="font-mono-tabular text-[0.72rem] font-semibold uppercase">
                  SAFE HOST PACING (MAX 3/SITE)
                </div>
                <p
                  className="text-[0.72rem]"
                  style={{ color: "var(--text-muted)" }}
                >
                  Caps concurrent tasks per platform at 3 (including subtitles) to prevent HTTP 429 rate-limits.
                </p>
              </div>
              <button
                type="button"
                onClick={() =>
                  update({ safeHostPacing: !settings.safeHostPacing })
                }
                className="h-8 px-3 border rounded-[2px] font-mono-tabular text-[0.72rem] uppercase cursor-pointer shrink-0"
                style={{
                  borderColor: settings.safeHostPacing
                    ? "var(--accent)"
                    : "var(--border-hairline)",
                  backgroundColor: settings.safeHostPacing
                    ? "var(--accent)"
                    : "var(--bg-canvas)",
                  color: settings.safeHostPacing
                    ? "var(--accent-fg)"
                    : "var(--text-secondary)",
                }}
              >
                {settings.safeHostPacing ? "ON" : "OFF"}
              </button>
            </div>
          </div>

          {/* 03 Download Speed Limit (Presets + Synced Slider) */}
          <div className="p-4 space-y-3">
            <div className="flex items-center justify-between">
              <SectionLabel index="03" title="DOWNLOAD SPEED LIMIT" />
              <span
                className="font-mono-tabular text-xs font-bold"
                style={{
                  color: settings.speedLimit
                    ? "var(--accent)"
                    : "var(--text-secondary)",
                }}
              >
                {currentSpeedLabel}
              </span>
            </div>

            {/* Preset Buttons (clicking moves slider too) */}
            <div className="grid grid-cols-4 gap-1">
              {SPEED_PRESETS.map((preset) => {
                const active =
                  (settings.speedLimit || "").toUpperCase() ===
                  preset.value.toUpperCase();
                return (
                  <button
                    key={preset.label}
                    type="button"
                    onClick={() => update({ speedLimit: preset.value })}
                    className="h-8 border rounded-[2px] font-mono-tabular text-[0.72rem] cursor-pointer transition-colors"
                    style={{
                      borderColor: active
                        ? "var(--accent)"
                        : "var(--border-hairline)",
                      backgroundColor: active
                        ? "var(--accent)"
                        : "var(--bg-canvas)",
                      color: active ? "var(--accent-fg)" : "var(--text-primary)",
                    }}
                  >
                    {preset.label}
                  </button>
                );
              })}
            </div>

            {/* Precision Swiss Range Slider */}
            <div className="pt-1.5 space-y-1.5">
              <input
                type="range"
                min={0}
                max={SPEED_STOPS.length - 1}
                step={1}
                value={sliderIndex}
                onChange={(e) => {
                  const idx = Number(e.target.value);
                  const stop = SPEED_STOPS[idx];
                  if (stop) {
                    update({ speedLimit: stop.value });
                  }
                }}
                aria-label="Download speed limit slider"
                className="swiss-slider"
                style={{
                  background: `linear-gradient(to right, var(--accent) 0%, var(--accent) ${sliderPct}%, var(--border-strong) ${sliderPct}%, var(--border-strong) 100%)`,
                }}
              />
              <div
                className="flex items-center justify-between font-mono-tabular text-[0.68rem] uppercase"
                style={{ color: "var(--text-muted)" }}
              >
                <span>100K</span>
                <span>1M</span>
                <span>5M</span>
                <span>25M</span>
                <span>MAX</span>
              </div>
            </div>

            <p
              className="text-[0.74rem]"
              style={{ color: "var(--text-muted)" }}
            >
              Per-task bandwidth cap passed to <code className="font-mono-tabular">--limit-rate</code> (applies to newly started tasks).
            </p>

            {/* Max File Size Cap (Q2, Q7) */}
            <div
              className="pt-2.5 border-t space-y-2"
              style={{ borderColor: "var(--border-hairline)" }}
            >
              <div className="flex items-center justify-between">
                <span className="font-mono-tabular text-[0.72rem] font-semibold uppercase">
                  MAX FILE SIZE CAP
                </span>
                <span
                  className="font-mono-tabular text-[0.72rem] font-bold"
                  style={{
                    color:
                      settings.maxFileSizeGb > 0
                        ? "var(--accent)"
                        : "var(--text-secondary)",
                  }}
                >
                  {settings.maxFileSizeGb > 0
                    ? `${settings.maxFileSizeGb} GB`
                    : "UNLIMITED"}
                </span>
              </div>
              <div className="grid grid-cols-6 gap-1">
                {MAX_FILE_SIZE_OPTIONS.map((opt) => {
                  const active = settings.maxFileSizeGb === opt.value;
                  return (
                    <button
                      key={opt.label}
                      type="button"
                      onClick={() => update({ maxFileSizeGb: opt.value })}
                      className="h-8 border rounded-[2px] font-mono-tabular text-[0.7rem] cursor-pointer transition-colors"
                      style={{
                        borderColor: active
                          ? "var(--accent)"
                          : "var(--border-hairline)",
                        backgroundColor: active
                          ? "var(--accent)"
                          : "var(--bg-canvas)",
                        color: active
                          ? "var(--accent-fg)"
                          : "var(--text-primary)",
                      }}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
              <p
                className="text-[0.72rem]"
                style={{ color: "var(--text-muted)" }}
              >
                Enforced via <code className="font-mono-tabular">--max-filesize</code> and live byte monitoring (default 8 GB).
              </p>
            </div>
          </div>

          {/* 04 Color Theme Presets + Custom Picker */}
          <div className="p-4 space-y-3">
            <div className="flex items-center justify-between">
              <SectionLabel index="04" title="COLOR THEME" />
              <span
                className="font-mono-tabular text-[0.72rem] uppercase"
                style={{ color: "var(--text-secondary)" }}
              >
                {settings.colorPreset === "custom"
                  ? "CUSTOM"
                  : (THEME_PRESETS.find((p) => p.id === settings.colorPreset)
                      ?.name ?? "VERMILION")}
              </span>
            </div>

            <div className="grid grid-cols-3 gap-1.5">
              {THEME_PRESETS.map((preset) => {
                const active = settings.colorPreset === preset.id;
                const modeColors =
                  settings.theme === "light" ? preset.light : preset.dark;
                return (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() => update({ colorPreset: preset.id })}
                    className="h-9 px-2 border rounded-[2px] flex items-center gap-2 font-mono-tabular text-[0.72rem] uppercase cursor-pointer transition-colors"
                    style={{
                      borderColor: active
                        ? "var(--accent)"
                        : "var(--border-hairline)",
                      backgroundColor: active
                        ? "var(--accent-soft)"
                        : "var(--bg-canvas)",
                      color: active ? "var(--accent)" : "var(--text-primary)",
                    }}
                  >
                    <span className="flex items-center shrink-0 border" style={{ borderColor: "var(--border-strong)" }}>
                      <span
                        className="w-2.5 h-3.5 block"
                        style={{ backgroundColor: modeColors.accent }}
                      />
                      <span
                        className="w-2 h-3.5 block"
                        style={{ backgroundColor: modeColors.canvas }}
                      />
                    </span>
                    <span className="truncate">{preset.name}</span>
                  </button>
                );
              })}

              {/* Custom Theme Button */}
              <button
                type="button"
                onClick={handleSelectCustomTheme}
                className="col-span-3 h-9 px-3 border rounded-[2px] flex items-center justify-between font-mono-tabular text-[0.74rem] uppercase cursor-pointer transition-colors"
                style={{
                  borderColor:
                    settings.colorPreset === "custom"
                      ? "var(--accent)"
                      : "var(--border-hairline)",
                  backgroundColor:
                    settings.colorPreset === "custom"
                      ? "var(--accent)"
                      : "var(--bg-canvas)",
                  color:
                    settings.colorPreset === "custom"
                      ? "var(--accent-fg)"
                      : "var(--text-primary)",
                }}
              >
                <span className="flex items-center gap-2">
                  <Palette className="w-3.5 h-3.5" />
                  <span>CUSTOM COLOR THEME</span>
                </span>
                <span className="flex items-center gap-1">
                  <span
                    className="w-3 h-3 border"
                    style={{
                      backgroundColor: settings.customAccent,
                      borderColor: "rgba(255,255,255,0.35)",
                    }}
                  />
                  <span
                    className="w-3 h-3 border"
                    style={{
                      backgroundColor: settings.customCanvas,
                      borderColor: "rgba(255,255,255,0.35)",
                    }}
                  />
                  <span
                    className="w-3 h-3 border"
                    style={{
                      backgroundColor: settings.customSurface,
                      borderColor: "rgba(255,255,255,0.35)",
                    }}
                  />
                </span>
              </button>
            </div>

            {settings.colorPreset === "custom" && (
              <div
                className="p-3 border rounded-[2px] space-y-2.5"
                style={{
                  borderColor: "var(--border-hairline)",
                  backgroundColor: "var(--bg-canvas)",
                }}
              >
                <div className="grid grid-cols-3 gap-2">
                  <ColorPickerField
                    label="ACCENT"
                    value={settings.customAccent}
                    onChange={(hex) => update({ customAccent: hex })}
                  />
                  <ColorPickerField
                    label="CANVAS"
                    value={settings.customCanvas}
                    onChange={(hex) => update({ customCanvas: hex })}
                  />
                  <ColorPickerField
                    label="SURFACE"
                    value={settings.customSurface}
                    onChange={(hex) => update({ customSurface: hex })}
                  />
                </div>
                <div className="flex items-center justify-between pt-1">
                  <span
                    className="text-[0.7rem]"
                    style={{ color: "var(--text-muted)" }}
                  >
                    Text & hairlines auto-adapt for contrast.
                  </span>
                  <button
                    type="button"
                    onClick={handleResetCustomTheme}
                    className="h-7 px-2 border rounded-[2px] font-mono-tabular text-[0.68rem] uppercase flex items-center gap-1 cursor-pointer hover:opacity-85"
                    style={{
                      borderColor: "var(--border-hairline)",
                      backgroundColor: "var(--bg-surface)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    <RotateCcw className="w-3 h-3" />
                    <span>RESET</span>
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* 05 Cookies Configuration */}
          <div className="p-4 space-y-3">
            <SectionLabel index="05" title="AUTHENTICATION COOKIES" />
            <div className="grid grid-cols-3 gap-1">
              {(
                [
                  { value: "none", label: "DISABLED" },
                  { value: "browser", label: "BROWSER" },
                  { value: "file", label: "COOKIES.TXT" },
                ] as { value: CookieMode; label: string }[]
              ).map((mode) => {
                const active = settings.cookieMode === mode.value;
                return (
                  <button
                    key={mode.value}
                    type="button"
                    onClick={() => update({ cookieMode: mode.value })}
                    className="h-8 border rounded-[2px] font-mono-tabular text-[0.72rem] uppercase cursor-pointer"
                    style={{
                      borderColor: active
                        ? "var(--accent)"
                        : "var(--border-hairline)",
                      backgroundColor: active
                        ? "var(--accent)"
                        : "var(--bg-canvas)",
                      color: active ? "var(--accent-fg)" : "var(--text-primary)",
                    }}
                  >
                    {mode.label}
                  </button>
                );
              })}
            </div>

            {settings.cookieMode === "browser" && (
              <div className="space-y-2 pt-1">
                <div className="grid grid-cols-4 gap-1">
                  {BROWSERS.map((b) => {
                    const active = settings.cookieBrowser === b.value;
                    return (
                      <button
                        key={b.value}
                        type="button"
                        onClick={() => update({ cookieBrowser: b.value })}
                        className="h-8 border rounded-[2px] font-mono-tabular text-[0.72rem] uppercase cursor-pointer"
                        style={{
                          borderColor: active
                            ? "var(--accent)"
                            : "var(--border-hairline)",
                          backgroundColor: active
                            ? "var(--accent-soft)"
                            : "var(--bg-canvas)",
                          color: active
                            ? "var(--accent)"
                            : "var(--text-secondary)",
                        }}
                      >
                        {b.label}
                      </button>
                    );
                  })}
                </div>
                <p
                  className="text-[0.74rem]"
                  style={{ color: "var(--text-muted)" }}
                >
                  Passes <code className="font-mono-tabular">--cookies-from-browser {settings.cookieBrowser}</code>. On Windows, Firefox works seamlessly; if Chrome/Edge locks its DB, use the <code className="font-mono-tabular">cookies.txt</code> fallback.
                </p>
              </div>
            )}

            {settings.cookieMode === "file" && (
              <div className="space-y-2 pt-1">
                <div className="flex gap-2">
                  <input
                    type="text"
                    readOnly
                    placeholder="Select Netscape cookies.txt file..."
                    value={settings.cookieFilePath}
                    className="flex-1 h-9 px-2.5 border rounded-[2px] font-mono-tabular text-xs outline-none truncate"
                    style={{
                      borderColor: "var(--border-hairline)",
                      backgroundColor: "var(--bg-canvas)",
                      color: "var(--text-primary)",
                    }}
                  />
                  <button
                    type="button"
                    onClick={onPickCookieFile}
                    className="h-9 px-3 border rounded-[2px] font-mono-tabular text-[0.74rem] uppercase flex items-center gap-1.5 cursor-pointer shrink-0"
                    style={{
                      borderColor: "var(--border-strong)",
                      backgroundColor: "var(--bg-canvas)",
                    }}
                  >
                    <FileText className="w-3.5 h-3.5" />
                    <span>PICK</span>
                  </button>
                </div>
                <p
                  className="text-[0.74rem]"
                  style={{ color: "var(--text-muted)" }}
                >
                  Netscape-format cookie file for age-restricted YouTube, private Facebook, or Instagram links.
                </p>
              </div>
            )}
          </div>

          {/* 06 Clipboard Auto-Detect */}
          <div className="p-4 space-y-2">
            <div className="flex items-center justify-between">
              <SectionLabel index="06" title="CLIPBOARD AUTO-DETECT" />
              <button
                type="button"
                onClick={() =>
                  update({ autoDetectClipboard: !settings.autoDetectClipboard })
                }
                className="h-8 px-3 border rounded-[2px] font-mono-tabular text-[0.72rem] uppercase cursor-pointer"
                style={{
                  borderColor: settings.autoDetectClipboard
                    ? "var(--accent)"
                    : "var(--border-hairline)",
                  backgroundColor: settings.autoDetectClipboard
                    ? "var(--accent)"
                    : "var(--bg-canvas)",
                  color: settings.autoDetectClipboard
                    ? "var(--accent-fg)"
                    : "var(--text-secondary)",
                }}
              >
                {settings.autoDetectClipboard ? "ENABLED" : "DISABLED"}
              </button>
            </div>
            <p
              className="text-[0.74rem]"
              style={{ color: "var(--text-muted)" }}
            >
              Automatically detects supported video URLs (YouTube, TikTok, X, Twitch, Facebook, Instagram, jav.guru, and 18+ sites) from your clipboard when Clipperino gains window focus.
            </p>
          </div>

          {/* 07 Keyboard Shortcuts (Customizable) */}
          <div className="p-4 space-y-2.5">
            <div className="flex items-center justify-between">
              <SectionLabel index="07" title="KEYBOARD SHORTCUTS" />
              <button
                type="button"
                onClick={() =>
                  update({ shortcuts: { ...DEFAULT_SHORTCUTS } })
                }
                className="h-7 px-2 border rounded-[2px] font-mono-tabular text-[0.68rem] uppercase flex items-center gap-1 cursor-pointer hover:opacity-85"
                style={{
                  borderColor: "var(--border-hairline)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-secondary)",
                }}
              >
                <RotateCcw className="w-3 h-3" />
                <span>RESET</span>
              </button>
            </div>
            <div
              className="border rounded-[2px] divide-y"
              style={{
                borderColor: "var(--border-hairline)",
                backgroundColor: "var(--bg-canvas)",
              }}
            >
              {SHORTCUT_FIELDS.map(({ key, label }) => {
                const isRec = recordingKey === key;
                const val =
                  settings.shortcuts?.[key] || DEFAULT_SHORTCUTS[key];
                return (
                  <div
                    key={key}
                    className="px-2.5 py-2 flex items-center justify-between gap-2"
                    style={{ borderColor: "var(--border-hairline)" }}
                  >
                    <span
                      className="font-mono-tabular text-[0.72rem] uppercase flex items-center gap-1.5"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      <Keyboard className="w-3 h-3 shrink-0" />
                      <span>{label}</span>
                    </span>
                    <button
                      type="button"
                      onClick={() => setRecordingKey(isRec ? null : key)}
                      className="h-7 px-2.5 border rounded-[2px] font-mono-tabular text-[0.7rem] uppercase cursor-pointer transition-colors"
                      style={{
                        borderColor: isRec
                          ? "var(--accent)"
                          : "var(--border-strong)",
                        backgroundColor: isRec
                          ? "var(--accent)"
                          : "var(--bg-surface)",
                        color: isRec
                          ? "var(--accent-fg)"
                          : "var(--text-primary)",
                      }}
                      title="Click then press a new key combination (Esc to cancel)"
                    >
                      {isRec ? "PRESS KEYS..." : val}
                    </button>
                  </div>
                );
              })}
            </div>
            <p
              className="text-[0.72rem]"
              style={{ color: "var(--text-muted)" }}
            >
              Click any binding and press your preferred key combo. Press <code className="font-mono-tabular">Esc</code> to cancel recording or close Settings.
            </p>
          </div>

          {/* 08 Bundled Sidecars & yt-dlp Updater */}
          <div className="p-4 space-y-2.5">
            <div className="flex items-center justify-between">
              <SectionLabel index="08" title="BUNDLED SIDECARS" />
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={ytDlpBusy}
                  onClick={onCheckYtDlpUpdate}
                  className="h-7 px-2 border rounded-[2px] font-mono-tabular text-[0.68rem] uppercase flex items-center gap-1 cursor-pointer disabled:opacity-45"
                  style={{
                    borderColor: "var(--border-hairline)",
                    backgroundColor: "var(--bg-canvas)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {ytDlpBusy ? (
                    <Loader2 className="w-3 h-3 animate-spin" />
                  ) : (
                    <RefreshCw className="w-3 h-3" />
                  )}
                  <span>CHECK</span>
                </button>
                <button
                  type="button"
                  disabled={ytDlpBusy}
                  onClick={onUpdateYtDlp}
                  className="h-7 px-2.5 rounded-[2px] font-mono-tabular text-[0.68rem] font-semibold uppercase flex items-center gap-1 cursor-pointer disabled:opacity-45"
                  style={{
                    backgroundColor: "var(--accent)",
                    color: "var(--accent-fg)",
                  }}
                >
                  <DownloadCloud className="w-3 h-3" />
                  <span>UPDATE YT-DLP</span>
                </button>
              </div>
            </div>

            <div
              className="border rounded-[2px] divide-y font-mono-tabular text-[0.74rem]"
              style={{
                borderColor: "var(--border-hairline)",
                backgroundColor: "var(--bg-canvas)",
              }}
            >
              <div className="p-2.5 flex items-center justify-between gap-2">
                <span style={{ color: "var(--text-secondary)" }}>YT-DLP</span>
                <span
                  style={{
                    color: sidecars?.ytDlpReady
                      ? "var(--status-ok)"
                      : "var(--status-err)",
                  }}
                >
                  {sidecars?.ytDlpVersion || "CHECKING..."}
                </span>
              </div>
              <div className="p-2.5 flex items-center justify-between gap-2">
                <span style={{ color: "var(--text-secondary)" }}>FFMPEG</span>
                <span
                  style={{
                    color: sidecars?.ffmpegReady
                      ? "var(--status-ok)"
                      : "var(--status-err)",
                  }}
                >
                  {sidecars?.ffmpegVersion || "CHECKING..."}
                </span>
              </div>
            </div>

            {ytDlpUpdate && (
              <div className="flex items-center justify-between gap-2">
                <p
                  className="font-mono-tabular text-[0.72rem]"
                  style={{
                    color: ytDlpUpdate.updateAvailable
                      ? "var(--accent)"
                      : "var(--text-secondary)",
                  }}
                >
                  {ytDlpUpdate.message}
                </p>
                <button
                  type="button"
                  onClick={onRefreshSidecars}
                  className="font-mono-tabular text-[0.68rem] underline cursor-pointer shrink-0"
                  style={{ color: "var(--text-muted)" }}
                >
                  RECHECK
                </button>
              </div>
            )}
          </div>

          {/* 09 App Auto-Update & Manual Update */}
          <div className="p-4 space-y-3">
            <div className="flex items-center justify-between">
              <SectionLabel index="09" title="APP UPDATES" />
              <span
                className="font-mono-tabular text-[0.72rem]"
                style={{ color: "var(--text-muted)" }}
              >
                v{appVersion}
              </span>
            </div>

            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <span
                  className="text-xs"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Auto-check on startup
                </span>
                <button
                  type="button"
                  onClick={() =>
                    update({ autoCheckUpdates: !settings.autoCheckUpdates })
                  }
                  className="h-7 px-2.5 border rounded-[2px] font-mono-tabular text-[0.7rem] uppercase cursor-pointer"
                  style={{
                    borderColor: settings.autoCheckUpdates
                      ? "var(--accent)"
                      : "var(--border-hairline)",
                    backgroundColor: settings.autoCheckUpdates
                      ? "var(--accent)"
                      : "var(--bg-canvas)",
                    color: settings.autoCheckUpdates
                      ? "var(--accent-fg)"
                      : "var(--text-secondary)",
                  }}
                >
                  {settings.autoCheckUpdates ? "ON" : "OFF"}
                </button>
              </div>

              <div className="flex items-center justify-between">
                <span
                  className="text-xs"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Auto-install when available
                </span>
                <button
                  type="button"
                  onClick={() =>
                    update({ autoInstallUpdates: !settings.autoInstallUpdates })
                  }
                  className="h-7 px-2.5 border rounded-[2px] font-mono-tabular text-[0.7rem] uppercase cursor-pointer"
                  style={{
                    borderColor: settings.autoInstallUpdates
                      ? "var(--accent)"
                      : "var(--border-hairline)",
                    backgroundColor: settings.autoInstallUpdates
                      ? "var(--accent)"
                      : "var(--bg-canvas)",
                    color: settings.autoInstallUpdates
                      ? "var(--accent-fg)"
                      : "var(--text-secondary)",
                  }}
                >
                  {settings.autoInstallUpdates ? "ON" : "OFF"}
                </button>
              </div>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={
                  appUpdate.status === "checking" ||
                  appUpdate.status === "downloading"
                }
                onClick={onCheckAppUpdate}
                className="flex-1 h-8 px-3 border rounded-[2px] font-mono-tabular text-[0.72rem] uppercase flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-45"
                style={{
                  borderColor: "var(--border-strong)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-primary)",
                }}
              >
                {appUpdate.status === "checking" ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="w-3.5 h-3.5" />
                )}
                <span>CHECK FOR UPDATES</span>
              </button>

              {appUpdate.status === "available" && (
                <button
                  type="button"
                  onClick={onInstallAppUpdate}
                  className="h-8 px-3 rounded-[2px] font-mono-tabular text-[0.72rem] font-semibold uppercase flex items-center gap-1.5 cursor-pointer"
                  style={{
                    backgroundColor: "var(--accent)",
                    color: "var(--accent-fg)",
                  }}
                >
                  <DownloadCloud className="w-3.5 h-3.5" />
                  <span>INSTALL v{appUpdate.version}</span>
                </button>
              )}
            </div>

            {appUpdate.status === "downloading" && (
              <div className="space-y-1">
                <div
                  className="h-[3px] w-full overflow-hidden"
                  style={{ backgroundColor: "var(--border-hairline)" }}
                >
                  <div
                    className="h-full transition-all duration-150"
                    style={{
                      width: `${Math.min(100, Math.max(0, appUpdate.progress))}%`,
                      backgroundColor: "var(--accent)",
                    }}
                  />
                </div>
                <div
                  className="font-mono-tabular text-[0.7rem] text-right"
                  style={{ color: "var(--accent)" }}
                >
                  DOWNLOADING {appUpdate.progress.toFixed(0)}%
                </div>
              </div>
            )}

            {appUpdate.message && (
              <p
                className="font-mono-tabular text-[0.72rem] break-words"
                style={{
                  color:
                    appUpdate.status === "error"
                      ? "var(--status-err)"
                      : appUpdate.status === "available"
                        ? "var(--accent)"
                        : "var(--text-secondary)",
                }}
              >
                {appUpdate.message}
              </p>
            )}
          </div>
        </div>
      </aside>
    </div>
  );
}

function ColorPickerField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (hex: string) => void;
}) {
  return (
    <label className="flex flex-col gap-1 cursor-pointer">
      <span
        className="font-mono-tabular text-[0.68rem] uppercase"
        style={{ color: "var(--text-secondary)" }}
      >
        {label}
      </span>
      <div
        className="h-8 px-1.5 border rounded-[2px] flex items-center gap-1.5"
        style={{
          borderColor: "var(--border-hairline)",
          backgroundColor: "var(--bg-surface)",
        }}
      >
        <input
          type="color"
          value={value}
          onChange={(e) => onChange(e.target.value.toUpperCase())}
          className="w-5 h-5 p-0 border-0 bg-transparent cursor-pointer shrink-0"
        />
        <span className="font-mono-tabular text-[0.68rem] uppercase truncate">
          {value}
        </span>
      </div>
    </label>
  );
}

function SectionLabel({ index, title }: { index: string; title: string }) {
  return (
    <div className="flex items-center gap-2">
      <span
        className="font-mono-tabular text-xs font-bold"
        style={{ color: "var(--accent)" }}
      >
        {index}
      </span>
      <span className="font-semibold text-xs tracking-[0.09em] uppercase">
        {title}
      </span>
    </div>
  );
}
