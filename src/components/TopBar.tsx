import { Settings, Sun, Moon, Cookie, Github } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { AppSettings } from "../types";

const GITHUB_REPO_URL = "https://github.com/klyde1101/Clipperino";

interface TopBarProps {
  settings: AppSettings;
  onToggleTheme: () => void;
  onOpenSettings: () => void;
}

export function TopBar({
  settings,
  onToggleTheme,
  onOpenSettings,
}: TopBarProps) {
  const isDark = settings.theme !== "light";

  const cookieLabel =
    settings.cookieMode === "browser"
      ? settings.cookieBrowser.toUpperCase()
      : settings.cookieMode === "file"
        ? "TXT"
        : "OFF";

  const handleOpenGitHub = async () => {
    try {
      await openUrl(GITHUB_REPO_URL);
    } catch {
      window.open(GITHUB_REPO_URL, "_blank", "noopener,noreferrer");
    }
  };

  return (
    <header
      className="h-12 shrink-0 flex items-center justify-between px-4 border-b select-none"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-hairline)",
      }}
    >
      {/* Left: Swiss Brand Grid Mark */}
      <div className="flex items-center gap-2">
        <span
          className="inline-block w-3 h-3 rounded-[1px]"
          style={{ backgroundColor: "var(--accent)" }}
          aria-hidden="true"
        />
        <span className="font-bold tracking-[0.14em] text-sm uppercase">
          CLIPPERINO
        </span>
      </div>

      {/* Right: Operational Controls */}
      <div className="flex items-center gap-1.5">
        {/* GitHub Repository Button */}
        <button
          type="button"
          onClick={handleOpenGitHub}
          className="h-8 w-8 flex items-center justify-center border rounded-[2px] transition-colors cursor-pointer hover:opacity-90"
          style={{
            borderColor: "var(--border-hairline)",
            backgroundColor: "var(--bg-canvas)",
            color: "var(--text-secondary)",
          }}
          title="Open Clipperino on GitHub"
          aria-label="Open Clipperino on GitHub"
        >
          <Github className="w-3.5 h-3.5" strokeWidth={1.6} />
        </button>

        {/* Cookies Indicator */}
        <button
          type="button"
          onClick={onOpenSettings}
          className="h-8 px-2.5 flex items-center gap-1.5 border rounded-[2px] text-[0.74rem] font-mono-tabular uppercase transition-colors cursor-pointer"
          style={{
            borderColor:
              settings.cookieMode !== "none"
                ? "var(--accent)"
                : "var(--border-hairline)",
            backgroundColor:
              settings.cookieMode !== "none"
                ? "var(--accent-soft)"
                : "var(--bg-canvas)",
            color:
              settings.cookieMode !== "none"
                ? "var(--accent)"
                : "var(--text-secondary)",
          }}
          title="Configure browser cookies or cookies.txt"
        >
          <Cookie className="w-3.5 h-3.5" strokeWidth={1.6} />
          <span>{cookieLabel}</span>
        </button>

        {/* 1-Click Light / Dark Toggle */}
        <button
          type="button"
          onClick={onToggleTheme}
          className="h-8 px-2.5 flex items-center gap-1.5 border rounded-[2px] text-[0.74rem] font-mono-tabular uppercase transition-colors cursor-pointer hover:opacity-90"
          style={{
            borderColor: "var(--border-hairline)",
            backgroundColor: "var(--bg-canvas)",
            color: "var(--text-primary)",
          }}
          title={isDark ? "Switch to Light Mode" : "Switch to Dark Mode"}
        >
          {isDark ? (
            <>
              <Sun className="w-3.5 h-3.5" strokeWidth={1.6} />
              <span className="hidden md:inline">LIGHT</span>
            </>
          ) : (
            <>
              <Moon className="w-3.5 h-3.5" strokeWidth={1.6} />
              <span className="hidden md:inline">DARK</span>
            </>
          )}
        </button>

        {/* Settings Drawer Button */}
        <button
          type="button"
          onClick={onOpenSettings}
          className="h-8 w-8 flex items-center justify-center border rounded-[2px] transition-colors cursor-pointer hover:opacity-90"
          style={{
            borderColor: "var(--border-hairline)",
            backgroundColor: "var(--bg-canvas)",
            color: "var(--text-primary)",
          }}
          title="Settings"
          aria-label="Open settings"
        >
          <Settings className="w-3.5 h-3.5" strokeWidth={1.6} />
        </button>
      </div>
    </header>
  );
}
