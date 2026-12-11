import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  ArrowRight,
  ClipboardPaste,
  Download,
  FolderOpen,
  Loader2,
  X,
  AlertTriangle,
  DownloadCloud,
} from "lucide-react";

import type {
  AppSettings,
  AppUpdateState,
  DownloadSelectionItem,
  DownloadTaskState,
  MediaAnalysis,
  SidecarStatus,
  YtDlpUpdateInfo,
} from "./types";
import {
  extractSupportedUrl,
  formatBytes,
  formatDuration,
  formatViews,
  platformBadgeLabel,
  platformBrandColor,
} from "./lib/formatters";
import { applyThemeToDocument } from "./lib/themes";
import {
  DEFAULT_SHORTCUTS,
  hasPrimaryModifier,
  isEditableTarget,
  matchesShortcut,
} from "./lib/shortcuts";
import { TopBar } from "./components/TopBar";
import { FormatMatrix } from "./components/FormatMatrix";
import { TransferQueue } from "./components/TransferQueue";
import { SettingsDrawer } from "./components/SettingsDrawer";

const DEFAULT_SETTINGS: AppSettings = {
  outputDir: "",
  maxConcurrency: 4,
  speedLimit: "",
  cookieMode: "none",
  cookieBrowser: "firefox",
  cookieFilePath: "",
  autoDetectClipboard: true,
  theme: "dark",
  colorPreset: "swiss-vermilion",
  customAccent: "#FF4522",
  customCanvas: "#0E0E0E",
  customSurface: "#171717",
  shortcuts: { ...DEFAULT_SHORTCUTS },
  autoCheckUpdates: true,
  autoInstallUpdates: false,
  maxFileSizeGb: 8,
  safeHostPacing: true,
};

export default function App() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [sidecars, setSidecars] = useState<SidecarStatus | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const [urlInput, setUrlInput] = useState("");
  const [analyzing, setAnalyzing] = useState(false);
  const [analyzeError, setAnalyzeError] = useState<string | null>(null);
  const [clipboardBanner, setClipboardBanner] = useState<string | null>(null);
  const [analysis, setAnalysis] = useState<MediaAnalysis | null>(null);

  const [selectedVideoIds, setSelectedVideoIds] = useState<Set<string>>(
    () => new Set()
  );
  const [selectedAudioIds, setSelectedAudioIds] = useState<Set<string>>(
    () => new Set()
  );
  const [selectedSubIds, setSelectedSubIds] = useState<Set<string>>(
    () => new Set()
  );

  const [tasks, setTasks] = useState<DownloadTaskState[]>([]);
  const [queueExpanded, setQueueExpanded] = useState(true);
  const [dispatching, setDispatching] = useState(false);

  const [ytDlpUpdate, setYtDlpUpdate] = useState<YtDlpUpdateInfo | null>(null);
  const [ytDlpBusy, setYtDlpBusy] = useState(false);
  const [appUpdate, setAppUpdate] = useState<AppUpdateState>({
    status: "idle",
    version: null,
    notes: null,
    progress: 0,
    message: "",
  });
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const [appVersion, setAppVersion] = useState("0.1.2");
  const [exitPromptOpen, setExitPromptOpen] = useState(false);
  const [shuttingDown, setShuttingDown] = useState(false);
  const pendingUpdateRef = useRef<Update | null>(null);
  const autoCheckedRef = useRef(false);
  const tasksRef = useRef<DownloadTaskState[]>(tasks);
  tasksRef.current = tasks;

  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  const lastDetectedUrlRef = useRef<string>("");
  const lastFocusCheckRef = useRef<number>(0);
  const analysisReqIdRef = useRef<number>(0);
  const analyzingRef = useRef(false);
  analyzingRef.current = analyzing;

  const urlInputRef = useRef<HTMLInputElement>(null);

  // Sync theme mode, preset, and custom colors onto document root
  useEffect(() => {
    applyThemeToDocument(settings);
  }, [
    settings.theme,
    settings.colorPreset,
    settings.customAccent,
    settings.customCanvas,
    settings.customSurface,
  ]);

  const refreshSidecars = useCallback(async () => {
    try {
      const status = await invoke<SidecarStatus>("get_sidecar_status");
      setSidecars(status);
    } catch {
      // ignore if outside Tauri preview
    }
  }, []);

  // Load settings, sidecar status, existing tasks, and subscribe to download-progress
  useEffect(() => {
    let unlistenProgress: (() => void) | null = null;

    (async () => {
      try {
        const [loadedSettings, loadedTasks] = await Promise.all([
          invoke<AppSettings>("get_settings"),
          invoke<DownloadTaskState[]>("get_download_tasks"),
        ]);
        setSettings(loadedSettings);
        setTasks(loadedTasks);
      } catch {
        // Fallback when running in pure browser mode
      }
      refreshSidecars();
      getVersion()
        .then((v) => {
          if (v) setAppVersion(v);
        })
        .catch(() => {});

      try {
        unlistenProgress = await listen<DownloadTaskState>(
          "download-progress",
          (event) => {
            const incoming = event.payload;
            setTasks((prev) => {
              const idx = prev.findIndex((t) => t.taskId === incoming.taskId);
              if (idx === -1) {
                return [incoming, ...prev];
              }
              const next = [...prev];
              next[idx] = incoming;
              return next;
            });
          }
        );
      } catch {
        // ignore outside Tauri
      }
    })();

    return () => {
      if (unlistenProgress) unlistenProgress();
    };
  }, [refreshSidecars]);

  const persistSettings = useCallback(async (next: AppSettings) => {
    const previous = settingsRef.current;
    setSettings(next);
    try {
      const saved = await invoke<AppSettings>("update_settings", {
        newSettings: next,
      });
      setSettings(saved);
    } catch (err) {
      setSettings(previous);
      setAnalyzeError(
        `Failed to save settings: ${typeof err === "string" ? err : String(err)}`
      );
    }
  }, []);

  const handleToggleTheme = useCallback(() => {
    const cur = settingsRef.current;
    const nextTheme = cur.theme === "light" ? "dark" : "light";
    if (cur.colorPreset === "custom") {
      persistSettings({
        ...cur,
        theme: nextTheme,
        customCanvas: nextTheme === "light" ? "#F4F3EF" : "#0E0E0E",
        customSurface: nextTheme === "light" ? "#FFFFFF" : "#171717",
      });
    } else {
      persistSettings({ ...cur, theme: nextTheme });
    }
  }, [persistSettings]);

  const runAnalyze = useCallback(
    async (rawUrl: string, fromClipboard = false) => {
      const trimmed = rawUrl.trim();
      if (!trimmed) return;

      const reqId = ++analysisReqIdRef.current;
      analyzingRef.current = true;
      setUrlInput(trimmed);
      setAnalyzeError(null);
      setAnalyzing(true);
      if (fromClipboard) {
        setClipboardBanner("CLIPBOARD LINK CAPTURED");
      } else {
        setClipboardBanner(null);
      }

      try {
        const result = await invoke<MediaAnalysis>("analyze_url", {
          url: trimmed,
        });
        if (reqId !== analysisReqIdRef.current) return;
        setAnalysis(result);
        setSelectedVideoIds(new Set());
        setSelectedAudioIds(new Set());
        setSelectedSubIds(new Set());
        lastDetectedUrlRef.current = trimmed;
      } catch (err) {
        if (reqId !== analysisReqIdRef.current) return;
        setAnalyzeError(
          typeof err === "string" ? err : String(err ?? "Analysis failed")
        );
      } finally {
        if (reqId === analysisReqIdRef.current) {
          analyzingRef.current = false;
          setAnalyzing(false);
        }
      }
    },
    []
  );

  const handleCancelAnalyze = useCallback(async () => {
    analysisReqIdRef.current += 1;
    analyzingRef.current = false;
    setAnalyzing(false);
    try {
      await invoke("cancel_analysis");
    } catch {
      // ignore
    }
  }, []);

  // Window-focus clipboard auto-detect for YouTube / Facebook / Instagram links
  const checkClipboardOnFocus = useCallback(async () => {
    const now = Date.now();
    if (now - lastFocusCheckRef.current < 500) return;
    lastFocusCheckRef.current = now;

    if (!settingsRef.current.autoDetectClipboard || analyzingRef.current) {
      return;
    }
    try {
      const text = await readText();
      if (!text) return;
      const detected = extractSupportedUrl(text);
      if (!detected) return;
      if (detected.url === lastDetectedUrlRef.current) return;

      lastDetectedUrlRef.current = detected.url;
      runAnalyze(detected.url, true);
    } catch {
      // Clipboard may contain non-text (image/files) or be empty
    }
  }, [runAnalyze]);

  useEffect(() => {
    let unlistenFocus: (() => void) | null = null;

    const onDomFocus = () => {
      checkClipboardOnFocus();
    };
    window.addEventListener("focus", onDomFocus);

    (async () => {
      try {
        unlistenFocus = await getCurrentWindow().onFocusChanged(
          ({ payload: focused }) => {
            if (focused) {
              checkClipboardOnFocus();
            }
          }
        );
      } catch {
        // ignore outside Tauri
      }
    })();

    return () => {
      window.removeEventListener("focus", onDomFocus);
      if (unlistenFocus) unlistenFocus();
    };
  }, [checkClipboardOnFocus]);

  // Dismiss clipboard banner after 4s
  useEffect(() => {
    if (!clipboardBanner) return;
    const t = setTimeout(() => setClipboardBanner(null), 4000);
    return () => clearTimeout(t);
  }, [clipboardBanner]);

  const handleManualPaste = useCallback(async () => {
    try {
      const text = await readText();
      if (text && text.trim()) {
        const detected = extractSupportedUrl(text);
        const target = detected ? detected.url : text.trim();
        lastDetectedUrlRef.current = target;
        runAnalyze(target, false);
      }
    } catch {
      urlInputRef.current?.focus();
    }
  }, [runAnalyze]);

  // Selection toggles
  const toggleSetItem = (
    setter: React.Dispatch<React.SetStateAction<Set<string>>>,
    id: string
  ) => {
    setter((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleClearColumn = useCallback((col: "video" | "audio" | "subtitle") => {
    if (col === "video") setSelectedVideoIds(new Set());
    if (col === "audio") setSelectedAudioIds(new Set());
    if (col === "subtitle") setSelectedSubIds(new Set());
  }, []);

  const handleClearAllSelections = useCallback(() => {
    setSelectedVideoIds(new Set());
    setSelectedAudioIds(new Set());
    setSelectedSubIds(new Set());
  }, []);

  // Build selected download items payload
  const selectedItems = useMemo<DownloadSelectionItem[]>(() => {
    if (!analysis) return [];
    const items: DownloadSelectionItem[] = [];

    for (const vid of analysis.videoFormats) {
      if (selectedVideoIds.has(vid.id)) {
        items.push({
          kind: "video",
          url: analysis.webpageUrl || analysis.url,
          referer: analysis.referer ?? null,
          title: analysis.title,
          platform: analysis.platform,
          formatId: vid.formatId,
          pairedAudioId: vid.pairedAudioId,
          isProgressive: vid.isProgressive,
          targetExt: vid.ext,
          subLang: null,
          subIsAuto: false,
          label: vid.label,
          estimatedBytes: vid.filesizeBytes,
        });
      }
    }

    for (const aud of analysis.audioFormats) {
      if (selectedAudioIds.has(aud.id)) {
        items.push({
          kind: "audio",
          url: analysis.webpageUrl || analysis.url,
          referer: analysis.referer ?? null,
          title: analysis.title,
          platform: analysis.platform,
          formatId: aud.formatId,
          pairedAudioId: null,
          isProgressive: true,
          targetExt: aud.ext,
          subLang: null,
          subIsAuto: false,
          label: `${aud.label} .${aud.ext.toUpperCase()}`,
          estimatedBytes: aud.filesizeBytes,
        });
      }
    }

    for (const sub of analysis.subtitleTracks) {
      if (selectedSubIds.has(sub.id)) {
        items.push({
          kind: "subtitle",
          url: analysis.webpageUrl || analysis.url,
          referer: analysis.referer ?? null,
          title: analysis.title,
          platform: analysis.platform,
          formatId: sub.id,
          pairedAudioId: null,
          isProgressive: true,
          targetExt: sub.ext,
          subLang: sub.langCode,
          subIsAuto: sub.isAuto,
          label: sub.label,
          estimatedBytes: null,
        });
      }
    }

    return items;
  }, [analysis, selectedVideoIds, selectedAudioIds, selectedSubIds]);

  const totalEstimatedBytes = useMemo(() => {
    let sum = 0;
    for (const item of selectedItems) {
      if (item.estimatedBytes) sum += item.estimatedBytes;
    }
    return sum > 0 ? sum : null;
  }, [selectedItems]);

  const handleStartDownloads = useCallback(async () => {
    if (selectedItems.length === 0 || dispatching) return;
    setDispatching(true);
    setAnalyzeError(null);
    try {
      const created = await invoke<DownloadTaskState[]>("start_downloads", {
        items: selectedItems,
      });
      setTasks((prev) => {
        const existingIds = new Set(prev.map((t) => t.taskId));
        const fresh = created.filter((c) => !existingIds.has(c.taskId));
        return [...fresh.reverse(), ...prev];
      });
      setQueueExpanded(true);
      handleClearAllSelections();
    } catch (err) {
      setAnalyzeError(
        typeof err === "string" ? err : String(err ?? "Failed to start downloads")
      );
    } finally {
      setDispatching(false);
    }
  }, [dispatching, handleClearAllSelections, selectedItems]);

  const handleCancelTask = useCallback(async (taskId: string) => {
    try {
      await invoke("cancel_download", { taskId });
    } catch (err) {
      setAnalyzeError(
        `Failed to cancel download: ${typeof err === "string" ? err : String(err)}`
      );
    }
  }, []);

  const handleRetryTask = useCallback(async (taskId: string) => {
    try {
      const updated = await invoke<DownloadTaskState>("retry_download", {
        taskId,
      });
      setTasks((prev) =>
        prev.map((t) => (t.taskId === updated.taskId ? updated : t))
      );
    } catch (err) {
      setAnalyzeError(
        typeof err === "string" ? err : String(err ?? "Retry failed")
      );
    }
  }, []);

  const handleCheckYtDlpUpdate = useCallback(async () => {
    setYtDlpBusy(true);
    try {
      const info = await invoke<YtDlpUpdateInfo>("check_yt_dlp_latest");
      setYtDlpUpdate(info);
    } catch (err) {
      setYtDlpUpdate({
        currentVersion: sidecars?.ytDlpVersion || "unknown",
        latestVersion: "",
        updateAvailable: false,
        updated: false,
        message: typeof err === "string" ? err : String(err),
      });
    } finally {
      setYtDlpBusy(false);
    }
  }, [sidecars?.ytDlpVersion]);

  const handleUpdateYtDlp = useCallback(async () => {
    setYtDlpBusy(true);
    try {
      const info = await invoke<YtDlpUpdateInfo>("update_yt_dlp");
      setYtDlpUpdate(info);
      refreshSidecars();
      getVersion()
        .then((v) => {
          if (v) setAppVersion(v);
        })
        .catch(() => {});
    } catch (err) {
      setYtDlpUpdate({
        currentVersion: sidecars?.ytDlpVersion || "unknown",
        latestVersion: "",
        updateAvailable: false,
        updated: false,
        message: typeof err === "string" ? err : String(err),
      });
    } finally {
      setYtDlpBusy(false);
    }
  }, [refreshSidecars, sidecars?.ytDlpVersion]);

  const installPendingUpdate = useCallback(async (updateObj: Update) => {
    setAppUpdate({
      status: "downloading",
      version: updateObj.version,
      notes: updateObj.body ?? null,
      progress: 0,
      message: `Downloading Clipperino v${updateObj.version}...`,
    });
    let downloaded = 0;
    let total = 0;
    try {
      await updateObj.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          const pct = total > 0 ? Math.min(99, (downloaded / total) * 100) : 50;
          setAppUpdate((prev) => ({ ...prev, progress: pct }));
        } else if (event.event === "Finished") {
          setAppUpdate((prev) => ({
            ...prev,
            progress: 100,
            message: "Update installed. Restarting...",
          }));
        }
      });
      await relaunch();
    } catch (err) {
      setAppUpdate({
        status: "error",
        version: updateObj.version,
        notes: null,
        progress: 0,
        message: `Update failed: ${err instanceof Error ? err.message : String(err)}`,
      });
    }
  }, []);

  const handleCheckAppUpdate = useCallback(
    async (silent = false) => {
      if (!silent) {
        setAppUpdate({
          status: "checking",
          version: null,
          notes: null,
          progress: 0,
          message: "Checking for updates...",
        });
      }
      try {
        const update = await check();
        if (update) {
          pendingUpdateRef.current = update;
          setUpdateBannerDismissed(false);
          setAppUpdate({
            status: "available",
            version: update.version,
            notes: update.body ?? null,
            progress: 0,
            message: `Clipperino v${update.version} is available.`,
          });
          if (settingsRef.current.autoInstallUpdates) {
            await installPendingUpdate(update);
          }
        } else if (!silent) {
          setAppUpdate({
            status: "up-to-date",
            version: null,
            notes: null,
            progress: 0,
            message: "Clipperino is up to date.",
          });
        }
      } catch (err) {
        if (!silent) {
          setAppUpdate({
            status: "error",
            version: null,
            notes: null,
            progress: 0,
            message: `Update check failed: ${err instanceof Error ? err.message : String(err)}`,
          });
        }
      }
    },
    [installPendingUpdate]
  );

  const handleInstallAppUpdate = useCallback(async () => {
    if (pendingUpdateRef.current) {
      await installPendingUpdate(pendingUpdateRef.current);
    }
  }, [installPendingUpdate]);

  // Auto-check for app updates on startup if enabled
  useEffect(() => {
    if (autoCheckedRef.current) return;
    if (!settings.outputDir) return; // wait until persisted settings load
    autoCheckedRef.current = true;
    if (settings.autoCheckUpdates) {
      handleCheckAppUpdate(true);
    }
  }, [handleCheckAppUpdate, settings.autoCheckUpdates, settings.outputDir]);

  // Global customizable keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && settingsOpen) {
        e.preventDefault();
        setSettingsOpen(false);
        return;
      }

      const sc = {
        ...DEFAULT_SHORTCUTS,
        ...settingsRef.current.shortcuts,
      };
      const inEditable = isEditableTarget(e.target);
      const canFire = (binding: string) =>
        (!inEditable || hasPrimaryModifier(binding)) &&
        matchesShortcut(e, binding);

      if (canFire(sc.openSettings)) {
        e.preventDefault();
        setSettingsOpen((v) => !v);
        return;
      }
      if (canFire(sc.toggleTheme)) {
        e.preventDefault();
        handleToggleTheme();
        return;
      }
      if (canFire(sc.focusUrl)) {
        e.preventDefault();
        urlInputRef.current?.focus();
        urlInputRef.current?.select();
        return;
      }
      if (canFire(sc.pasteAndAnalyze)) {
        e.preventDefault();
        handleManualPaste();
        return;
      }
      if (canFire(sc.startDownload)) {
        if (selectedItems.length > 0 && !dispatching) {
          e.preventDefault();
          handleStartDownloads();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    dispatching,
    handleManualPaste,
    handleStartDownloads,
    handleToggleTheme,
    selectedItems.length,
    settingsOpen,
  ]);

  // Window close confirmation when active downloads are running (Q3, Q8)
  useEffect(() => {
    let unlistenClose: (() => void) | null = null;
    (async () => {
      try {
        unlistenClose = await getCurrentWindow().onCloseRequested(
          async (event) => {
            const hasActive = tasksRef.current.some(
              (t) =>
                t.status === "queued" ||
                t.status === "downloading" ||
                t.status === "remuxing"
            );
            if (hasActive) {
              event.preventDefault();
              setExitPromptOpen(true);
            } else {
              try {
                await invoke("cancel_analysis");
              } catch {
                // best-effort teardown
              }
            }
          }
        );
      } catch {
        // ignore outside Tauri
      }
    })();
    return () => {
      if (unlistenClose) unlistenClose();
    };
  }, []);

  const handleConfirmCancelAndExit = useCallback(async () => {
    setShuttingDown(true);
    try {
      await invoke("shutdown_active_tasks");
    } catch {
      // proceed with destroy so user is never trapped
    } finally {
      try {
        await getCurrentWindow().destroy();
      } catch {
        setShuttingDown(false);
        setExitPromptOpen(false);
      }
    }
  }, []);

  const handleCancelAll = useCallback(async () => {
    try {
      await invoke("cancel_all_downloads");
    } catch (err) {
      setAnalyzeError(
        `Failed to cancel all downloads: ${typeof err === "string" ? err : String(err)}`
      );
    }
  }, []);

  const handleClearFinished = useCallback(async () => {
    try {
      const remaining = await invoke<DownloadTaskState[]>(
        "clear_finished_downloads"
      );
      setTasks(remaining);
    } catch (err) {
      setAnalyzeError(
        `Failed to clear history: ${typeof err === "string" ? err : String(err)}`
      );
    }
  }, []);

  const handlePickOutputDir = useCallback(async () => {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: "Select Clipperino Output Directory",
      });
      if (typeof selected === "string" && selected) {
        persistSettings({ ...settingsRef.current, outputDir: selected });
      }
    } catch {
      // ignore
    }
  }, [persistSettings]);

  const handlePickCookieFile = useCallback(async () => {
    try {
      const selected = await openDialog({
        directory: false,
        multiple: false,
        title: "Select cookies.txt (Netscape format)",
        filters: [{ name: "Cookies File", extensions: ["txt"] }],
      });
      if (typeof selected === "string" && selected) {
        persistSettings({
          ...settingsRef.current,
          cookieMode: "file",
          cookieFilePath: selected,
        });
      }
    } catch {
      // ignore
    }
  }, [persistSettings]);

  const handleOpenPath = useCallback(async (path: string) => {
    if (!path) return;
    try {
      await openPath(path);
    } catch {
      // ignore
    }
  }, []);

  const handleRevealFile = useCallback(async (path: string) => {
    if (!path) return;
    try {
      await revealItemInDir(path);
    } catch {
      // ignore
    }
  }, []);

  const detectedInputPlatform = useMemo(
    () => extractSupportedUrl(urlInput)?.platform ?? null,
    [urlInput]
  );

  return (
    <div
      className="h-screen w-screen flex flex-col overflow-hidden"
      style={{
        backgroundColor: "var(--bg-canvas)",
        color: "var(--text-primary)",
      }}
    >
      {/* Top Swiss Utility Bar */}
      <TopBar
        settings={settings}
        onToggleTheme={handleToggleTheme}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      {/* URL Command Strip */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          runAnalyze(urlInput, false);
        }}
        className="shrink-0 border-b flex items-stretch h-12"
        style={{
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-hairline)",
        }}
      >
        {/* Platform Indicator Cell */}
        <div
          className="px-3.5 border-r flex items-center gap-2 shrink-0 select-none transition-colors"
          style={{
            borderColor: "var(--border-hairline)",
            backgroundColor: detectedInputPlatform
              ? platformBrandColor(detectedInputPlatform)
              : "var(--bg-surface)",
          }}
        >
          <span
            className="font-mono-tabular text-[0.74rem] font-semibold tracking-wider uppercase"
            style={{
              color: detectedInputPlatform ? "#FFFFFF" : "var(--text-muted)",
            }}
          >
            {detectedInputPlatform
              ? platformBadgeLabel(detectedInputPlatform)
              : "URL"}
          </span>
        </div>

        {/* Input */}
        <div className="flex-1 flex items-center px-3 gap-2 min-w-0">
          <input
            ref={urlInputRef}
            type="text"
            value={urlInput}
            onChange={(e) => setUrlInput(e.target.value)}
            onPaste={(e) => {
              const pasted = e.clipboardData.getData("text");
              const detected = extractSupportedUrl(pasted);
              if (detected) {
                e.preventDefault();
                lastDetectedUrlRef.current = detected.url;
                runAnalyze(detected.url, false);
              }
            }}
            placeholder="Paste YouTube, TikTok, X, Twitch, FB, IG, or 18+ video URL — or copy a link and focus this window..."
            className="w-full h-full bg-transparent outline-none text-sm font-mono-tabular"
            style={{ color: "var(--text-primary)" }}
            spellCheck={false}
          />

          {clipboardBanner && (
            <span
              className="shrink-0 font-mono-tabular text-[0.68rem] px-2 py-0.5 border rounded-[2px] uppercase"
              style={{
                borderColor: "var(--accent)",
                backgroundColor: "var(--accent-soft)",
                color: "var(--accent)",
              }}
            >
              {clipboardBanner}
            </span>
          )}

          {urlInput && !analyzing && (
            <button
              type="button"
              onClick={() => {
                setUrlInput("");
                setAnalyzeError(null);
                urlInputRef.current?.focus();
              }}
              className="p-1 cursor-pointer opacity-60 hover:opacity-100"
              title="Clear URL"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>

        {/* Paste Button */}
        <button
          type="button"
          onClick={handleManualPaste}
          disabled={analyzing}
          className="px-3.5 border-l flex items-center gap-1.5 font-mono-tabular text-xs uppercase cursor-pointer transition-colors hover:opacity-85 disabled:opacity-40"
          style={{
            borderColor: "var(--border-hairline)",
            backgroundColor: "var(--bg-surface)",
            color: "var(--text-secondary)",
          }}
          title="Paste from clipboard & analyze"
        >
          <ClipboardPaste className="w-3.5 h-3.5" />
          <span className="hidden sm:inline">PASTE</span>
        </button>

        {/* Primary Analyze / Cancel CTA */}
        {analyzing ? (
          <button
            type="button"
            onClick={handleCancelAnalyze}
            className="px-5 flex items-center gap-2 font-mono-tabular text-xs font-semibold tracking-wider uppercase cursor-pointer transition-colors"
            style={{
              backgroundColor: "var(--bg-elevated)",
              color: "var(--accent)",
              borderLeft: "1px solid var(--border-hairline)",
            }}
            title="Cancel running analysis"
          >
            <Loader2 className="w-3.5 h-3.5 animate-spin" />
            <span>CANCEL</span>
          </button>
        ) : (
          <button
            type="submit"
            disabled={!urlInput.trim()}
            className="px-5 flex items-center gap-2 font-mono-tabular text-xs font-semibold tracking-wider uppercase cursor-pointer transition-colors disabled:opacity-40"
            style={{
              backgroundColor: "var(--accent)",
              color: "var(--accent-fg)",
            }}
          >
            <span>ANALYZE</span>
            <ArrowRight className="w-3.5 h-3.5" />
          </button>
        )}
      </form>

      {/* App Update Available Banner */}
      {appUpdate.status === "available" && !updateBannerDismissed && (
        <div
          className="shrink-0 px-4 py-2 border-b flex items-center justify-between gap-3 font-mono-tabular text-xs"
          style={{
            borderColor: "var(--accent)",
            backgroundColor: "var(--accent-soft)",
            color: "var(--text-primary)",
          }}
        >
          <div className="flex items-center gap-2">
            <DownloadCloud
              className="w-4 h-4 shrink-0"
              style={{ color: "var(--accent)" }}
            />
            <span>
              CLIPPERINO v{appUpdate.version} AVAILABLE
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleInstallAppUpdate}
              className="h-7 px-3 rounded-[2px] font-semibold uppercase cursor-pointer"
              style={{
                backgroundColor: "var(--accent)",
                color: "var(--accent-fg)",
              }}
            >
              UPDATE & RESTART
            </button>
            <button
              type="button"
              onClick={() => setUpdateBannerDismissed(true)}
              className="p-1 cursor-pointer opacity-70 hover:opacity-100"
              aria-label="Dismiss update banner"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* Error Strip */}
      {analyzeError && (
        <div
          className="shrink-0 px-4 py-2.5 border-b flex items-start justify-between gap-3 font-mono-tabular text-xs"
          style={{
            borderColor: "var(--status-err)",
            backgroundColor: "rgba(255, 77, 79, 0.08)",
            color: "var(--status-err)",
          }}
        >
          <div className="flex items-start gap-2 min-w-0">
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            <span className="whitespace-pre-wrap break-words">
              {analyzeError}
            </span>
          </div>
          <button
            type="button"
            onClick={() => setAnalyzeError(null)}
            className="shrink-0 cursor-pointer hover:opacity-80"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      )}

      {/* Main Content Area: Either Media Strip + 3-Column Matrix OR Swiss Standby Grid */}
      {analysis ? (
        <>
          {/* Compact Media Metadata Strip */}
          <div
            className="shrink-0 border-b px-4 py-3 flex items-center gap-4"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-hairline)",
            }}
          >
            {analysis.thumbnail ? (
              <img
                src={analysis.thumbnail}
                alt=""
                className="w-28 h-16 object-cover shrink-0 border rounded-[1px]"
                style={{ borderColor: "var(--border-hairline)" }}
              />
            ) : (
              <div
                className="w-28 h-16 shrink-0 border flex items-center justify-center font-mono-tabular text-[10px] uppercase"
                style={{
                  borderColor: "var(--border-hairline)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-muted)",
                }}
              >
                NO THUMB
              </div>
            )}

            <div className="flex-1 min-w-0">
              <div className="flex items-center gap-2 mb-1">
                <span
                  className="font-mono-tabular text-[0.68rem] font-semibold px-1.5 py-0.5 rounded-[1px] uppercase"
                  style={{
                    backgroundColor: platformBrandColor(analysis.platform),
                    color: "#FFFFFF",
                  }}
                >
                  {platformBadgeLabel(analysis.platform)}
                </span>
                <span
                  className="font-mono-tabular text-[0.74rem] truncate"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {analysis.uploader}
                </span>
                {analysis.durationSec != null && (
                  <>
                    <span style={{ color: "var(--border-strong)" }}>·</span>
                    <span
                      className="font-mono-tabular text-[0.74rem]"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {formatDuration(analysis.durationSec)}
                    </span>
                  </>
                )}
                {analysis.viewCount != null && (
                  <>
                    <span style={{ color: "var(--border-strong)" }}>·</span>
                    <span
                      className="hidden sm:inline font-mono-tabular text-[0.74rem]"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {formatViews(analysis.viewCount)}
                    </span>
                  </>
                )}
              </div>
              <h1 className="text-sm font-semibold leading-snug truncate">
                {analysis.title}
              </h1>
            </div>

            {/* Quick Count Matrix */}
            <div
              className="hidden md:grid grid-cols-3 border rounded-[2px] divide-x shrink-0 font-mono-tabular text-center"
              style={{
                borderColor: "var(--border-hairline)",
                backgroundColor: "var(--bg-canvas)",
              }}
            >
              <MetricCell
                label="VID"
                value={String(analysis.videoFormats.length).padStart(2, "0")}
              />
              <MetricCell
                label="AUD"
                value={String(analysis.audioFormats.length).padStart(2, "0")}
              />
              <MetricCell
                label="SUB"
                value={String(analysis.subtitleTracks.length).padStart(2, "0")}
              />
            </div>
          </div>

          {/* 3-Column Swiss Multi-Select Matrix */}
          <FormatMatrix
            analysis={analysis}
            selectedVideoIds={selectedVideoIds}
            selectedAudioIds={selectedAudioIds}
            selectedSubIds={selectedSubIds}
            onToggleVideo={(id) => toggleSetItem(setSelectedVideoIds, id)}
            onToggleAudio={(id) => toggleSetItem(setSelectedAudioIds, id)}
            onToggleSub={(id) => toggleSetItem(setSelectedSubIds, id)}
            onClearColumn={handleClearColumn}
          />

          {/* Sticky Selection & Download Dispatch Bar */}
          <div
            className="shrink-0 h-12 px-4 border-t flex items-center justify-between gap-4"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-hairline)",
            }}
          >
            {/* Left: Selection Telemetry + Destination */}
            <div className="flex items-center gap-3 min-w-0 font-mono-tabular text-xs">
              <span
                className="font-semibold"
                style={{
                  color:
                    selectedItems.length > 0
                      ? "var(--text-primary)"
                      : "var(--text-muted)",
                }}
              >
                {selectedItems.length > 0
                  ? `${selectedItems.length} ITEM${selectedItems.length === 1 ? "" : "S"} SELECTED`
                  : "SELECT ANY COMBINATION ACROSS 01 / 02 / 03"}
              </span>

              {totalEstimatedBytes && (
                <>
                  <span style={{ color: "var(--border-strong)" }}>·</span>
                  <span style={{ color: "var(--accent)" }}>
                    ~{formatBytes(totalEstimatedBytes)}
                  </span>
                </>
              )}

              {settings.outputDir && (
                <button
                  type="button"
                  onClick={() => handleOpenPath(settings.outputDir)}
                  className="hidden lg:flex items-center gap-1.5 px-2 py-1 border rounded-[2px] text-[0.74rem] max-w-xs truncate cursor-pointer hover:opacity-85"
                  style={{
                    borderColor: "var(--border-hairline)",
                    backgroundColor: "var(--bg-canvas)",
                    color: "var(--text-secondary)",
                  }}
                  title={`Open destination: ${settings.outputDir}`}
                >
                  <FolderOpen className="w-3 h-3 shrink-0" />
                  <span className="truncate">{settings.outputDir}</span>
                </button>
              )}
            </div>

            {/* Right: Clear + Primary Accent Download CTA */}
            <div className="flex items-center gap-2 shrink-0">
              {selectedItems.length > 0 && (
                <button
                  type="button"
                  onClick={handleClearAllSelections}
                  className="h-8 px-3 border rounded-[2px] font-mono-tabular text-[0.74rem] uppercase cursor-pointer hover:opacity-85"
                  style={{
                    borderColor: "var(--border-strong)",
                    backgroundColor: "var(--bg-canvas)",
                    color: "var(--text-secondary)",
                  }}
                >
                  CLEAR
                </button>
              )}
              <button
                type="button"
                disabled={selectedItems.length === 0 || dispatching}
                onClick={handleStartDownloads}
                className="h-8 px-4 rounded-[2px] flex items-center gap-2 font-mono-tabular text-xs font-semibold tracking-wider uppercase cursor-pointer transition-opacity disabled:opacity-35"
                style={{
                  backgroundColor: "var(--accent)",
                  color: "var(--accent-fg)",
                }}
              >
                <Download className="w-3.5 h-3.5" />
                <span>
                  DOWNLOAD SELECTED ({selectedItems.length})
                </span>
              </button>
            </div>
          </div>
        </>
      ) : (
        /* Swiss Architectural Empty State */
        <main className="flex-1 min-h-0 flex flex-col justify-between p-8 overflow-y-auto">
          <div className="max-w-4xl w-full mx-auto my-auto">
            <div className="flex items-center gap-2 mb-3">
              <span
                className="w-2.5 h-2.5"
                style={{ backgroundColor: "var(--accent)" }}
              />
              <span
                className="font-mono-tabular text-xs uppercase tracking-[0.16em]"
                style={{ color: "var(--text-secondary)" }}
              >
                READY · CLIPBOARD AUTO-DETECT{" "}
                {settings.autoDetectClipboard ? "ON" : "OFF"}
              </span>
            </div>

            <h1 className="text-3xl sm:text-4xl font-bold tracking-tight leading-tight max-w-2xl">
              Multi-format lossless media extraction. Zero re-encoding.
            </h1>

            <p
              className="mt-3 text-sm max-w-xl leading-relaxed"
              style={{ color: "var(--text-secondary)" }}
            >
              Copy any YouTube, TikTok, X, Twitch, Facebook, Instagram, jav.guru,
              or supported 18+ video link and focus Clipperino — or paste
              directly above — to inspect streams across three independent
              columns and dispatch simultaneous downloads.
            </p>

            {/* Swiss 3-Column Spec Grid */}
            <div
              className="mt-8 grid grid-cols-1 sm:grid-cols-3 border rounded-[2px] divide-y sm:divide-y-0 sm:divide-x"
              style={{
                borderColor: "var(--border-hairline)",
                backgroundColor: "var(--bg-surface)",
              }}
            >
              <SpecCard
                num="01"
                title="VIDEO"
                body="Progressive streams direct; DASH 720p–4K paired with native audio via lossless ffmpeg -c copy remux."
              />
              <SpecCard
                num="02"
                title="AUDIO ONLY"
                body="Raw native .m4a (AAC) and .webm (Opus) streams without transcoding or generational loss."
              />
              <SpecCard
                num="03"
                title="SUBTITLES"
                body="Creator and auto-generated raw .vtt / .srt caption tracks downloaded independently."
              />
            </div>

            <div className="mt-6 flex flex-wrap items-center gap-2 font-mono-tabular text-[0.74rem]">
              <button
                type="button"
                onClick={handleManualPaste}
                className="h-9 px-3.5 rounded-[2px] flex items-center gap-2 font-semibold uppercase cursor-pointer"
                style={{
                  backgroundColor: "var(--accent)",
                  color: "var(--accent-fg)",
                }}
              >
                <ClipboardPaste className="w-3.5 h-3.5" />
                <span>PASTE FROM CLIPBOARD</span>
              </button>
              <span
                className="px-2.5 h-9 flex items-center border rounded-[2px] uppercase"
                style={{
                  borderColor: "var(--border-hairline)",
                  color: "var(--text-muted)",
                }}
              >
                SPEED CAP: {settings.speedLimit ? `${settings.speedLimit}/S` : "MAX"}
              </span>
              <span
                className="px-2.5 h-9 flex items-center border rounded-[2px] uppercase"
                style={{
                  borderColor: "var(--border-hairline)",
                  color: "var(--text-muted)",
                }}
              >
                ISOLATED TEMP DIRS · PROCESS-TREE CANCEL
              </span>
            </div>
          </div>
        </main>
      )}

      {/* Transfer Queue Dock */}
      <TransferQueue
        tasks={tasks}
        expanded={queueExpanded}
        onToggleExpand={() => setQueueExpanded((v) => !v)}
        onCancelTask={handleCancelTask}
        onRetryTask={handleRetryTask}
        onCancelAll={handleCancelAll}
        onClearFinished={handleClearFinished}
        onOpenFile={handleOpenPath}
        onRevealFile={handleRevealFile}
      />

      {/* Settings Slide-Over Drawer */}
      <SettingsDrawer
        open={settingsOpen}
        settings={settings}
        sidecars={sidecars}
        ytDlpUpdate={ytDlpUpdate}
        ytDlpBusy={ytDlpBusy}
        appUpdate={appUpdate}
        appVersion={appVersion}
        onClose={() => setSettingsOpen(false)}
        onSave={persistSettings}
        onPickOutputDir={handlePickOutputDir}
        onPickCookieFile={handlePickCookieFile}
        onRefreshSidecars={refreshSidecars}
        onCheckYtDlpUpdate={handleCheckYtDlpUpdate}
        onUpdateYtDlp={handleUpdateYtDlp}
        onCheckAppUpdate={() => handleCheckAppUpdate(false)}
        onInstallAppUpdate={handleInstallAppUpdate}
      />

      {/* Active-Download Close Confirmation Modal (Q8) */}
      {exitPromptOpen && (
        <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/70 p-4">
          <div
            className="w-full max-w-md border rounded-[2px] p-5 space-y-4"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-strong)",
            }}
          >
            <div className="flex items-center gap-2">
              <AlertTriangle
                className="w-4 h-4 shrink-0"
                style={{ color: "var(--accent)" }}
              />
              <h2 className="font-mono-tabular text-xs font-bold tracking-[0.14em] uppercase">
                ACTIVE DOWNLOADS IN PROGRESS
              </h2>
            </div>
            <p
              className="text-xs leading-relaxed"
              style={{ color: "var(--text-secondary)" }}
            >
              Closing Clipperino now will cancel all running downloads, terminate{" "}
              <code className="font-mono-tabular">yt-dlp</code> /{" "}
              <code className="font-mono-tabular">ffmpeg</code> process trees,
              and delete temporary staging files.
            </p>
            <div className="flex items-center justify-end gap-2 pt-1">
              <button
                type="button"
                disabled={shuttingDown}
                onClick={() => setExitPromptOpen(false)}
                className="h-9 px-3.5 border rounded-[2px] font-mono-tabular text-xs uppercase cursor-pointer disabled:opacity-45"
                style={{
                  borderColor: "var(--border-strong)",
                  backgroundColor: "var(--bg-canvas)",
                  color: "var(--text-primary)",
                }}
              >
                KEEP DOWNLOADING
              </button>
              <button
                type="button"
                disabled={shuttingDown}
                onClick={handleConfirmCancelAndExit}
                className="h-9 px-3.5 rounded-[2px] font-mono-tabular text-xs font-semibold uppercase flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
                style={{
                  backgroundColor: "var(--accent)",
                  color: "var(--accent-fg)",
                }}
              >
                {shuttingDown && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                <span>{shuttingDown ? "CLEANING UP..." : "CANCEL & EXIT"}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function MetricCell({ label, value }: { label: string; value: string }) {
  return (
    <div className="px-3 py-1.5" style={{ borderColor: "var(--border-hairline)" }}>
      <div
        className="text-[0.62rem] tracking-widest uppercase"
        style={{ color: "var(--text-muted)" }}
      >
        {label}
      </div>
      <div className="text-xs font-semibold">{value}</div>
    </div>
  );
}

function SpecCard({
  num,
  title,
  body,
}: {
  num: string;
  title: string;
  body: string;
}) {
  return (
    <div className="p-4" style={{ borderColor: "var(--border-hairline)" }}>
      <div className="flex items-baseline gap-2 mb-1.5">
        <span
          className="font-mono-tabular text-xs font-bold"
          style={{ color: "var(--accent)" }}
        >
          {num}
        </span>
        <span className="font-semibold text-xs tracking-[0.1em] uppercase">
          {title}
        </span>
      </div>
      <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
        {body}
      </p>
    </div>
  );
}
