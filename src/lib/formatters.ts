export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes <= 0) {
    return "—";
  }
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  const decimals = idx === 0 ? 0 : idx === 1 ? 0 : val >= 100 ? 0 : 1;
  return `${val.toFixed(decimals)} ${units[idx]}`;
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) {
    return "--:--";
  }
  const total = Math.round(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(s).padStart(2, "0");
  if (h > 0) {
    return `${String(h).padStart(2, "0")}:${mm}:${ss}`;
  }
  return `${mm}:${ss}`;
}

export function formatBitrate(kbps: number | null | undefined): string {
  if (kbps == null || !Number.isFinite(kbps) || kbps <= 0) {
    return "—";
  }
  if (kbps >= 1000) {
    return `${(kbps / 1000).toFixed(1)} Mbps`;
  }
  return `${Math.round(kbps)} kbps`;
}

export function formatSampleRate(hz: number | null | undefined): string {
  if (hz == null || !Number.isFinite(hz) || hz <= 0) {
    return "";
  }
  return `${(hz / 1000).toFixed(hz % 1000 === 0 ? 0 : 1)} kHz`;
}

export function formatViews(views: number | null | undefined): string {
  if (views == null || !Number.isFinite(views)) {
    return "";
  }
  if (views >= 1_000_000_000) return `${(views / 1_000_000_000).toFixed(1)}B VIEWS`;
  if (views >= 1_000_000) return `${(views / 1_000_000).toFixed(1)}M VIEWS`;
  if (views >= 1_000) return `${(views / 1_000).toFixed(1)}K VIEWS`;
  return `${views} VIEWS`;
}

export type SupportedPlatform = "youtube" | "twitch" | "facebook" | "instagram";

/**
 * Extracts and validates a YouTube, Twitch, Facebook, or Instagram media URL from raw text / clipboard.
 */
export function extractSupportedUrl(raw: string): { url: string; platform: SupportedPlatform } | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 2048) return null;

  // Match first http(s) URL in clipboard text
  const urlMatch = trimmed.match(/https?:\/\/[^\s"'<>]+/i);
  const candidate = urlMatch ? urlMatch[0] : trimmed;

  try {
    const parsed = new URL(candidate);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (parsed.username || parsed.password) return null;
    if (parsed.port && parsed.port !== "80" && parsed.port !== "443") return null;
    const host = parsed.hostname.toLowerCase().replace(/^www\./, "");

    if (
      host === "youtube.com" ||
      host === "youtu.be" ||
      host === "m.youtube.com" ||
      host === "music.youtube.com" ||
      host.endsWith(".youtube.com")
    ) {
      // Ensure it looks like a video/short/live/clip link rather than homepage
      const path = parsed.pathname;
      if (
        host === "youtu.be"
          ? path.length > 1
          : parsed.searchParams.has("v") ||
            path.startsWith("/shorts/") ||
            path.startsWith("/live/") ||
            path.startsWith("/embed/") ||
            path.startsWith("/clip/")
      ) {
        return { url: parsed.toString(), platform: "youtube" };
      }
      return null;
    }

    if (
      host === "twitch.tv" ||
      host === "m.twitch.tv" ||
      host === "clips.twitch.tv" ||
      host.endsWith(".twitch.tv")
    ) {
      const path = parsed.pathname;
      if (
        host === "clips.twitch.tv"
          ? path.length > 1
          : path.startsWith("/videos/") ||
            path.includes("/clip/") ||
            path.includes("/video/")
      ) {
        return { url: parsed.toString(), platform: "twitch" };
      }
      return null;
    }

    if (
      host === "facebook.com" ||
      host === "m.facebook.com" ||
      host === "web.facebook.com" ||
      host === "fb.watch" ||
      host.endsWith(".facebook.com")
    ) {
      const path = parsed.pathname;
      if (
        host === "fb.watch"
          ? path.length > 1
          : path.includes("/videos/") ||
            path.includes("/reel/") ||
            path.includes("/watch") ||
            path.includes("/share/v/") ||
            path.includes("/share/r/") ||
            parsed.searchParams.has("v")
      ) {
        return { url: parsed.toString(), platform: "facebook" };
      }
      return null;
    }

    if (
      host === "instagram.com" ||
      host === "instagr.am" ||
      host.endsWith(".instagram.com")
    ) {
      const path = parsed.pathname;
      if (
        path.startsWith("/reel/") ||
        path.startsWith("/reels/") ||
        path.startsWith("/p/") ||
        path.startsWith("/tv/") ||
        path.startsWith("/stories/")
      ) {
        return { url: parsed.toString(), platform: "instagram" };
      }
      return null;
    }

    return null;
  } catch {
    return null;
  }
}

export function platformBadgeLabel(platform: string): string {
  switch (platform.toLowerCase()) {
    case "youtube":
      return "YOUTUBE";
    case "twitch":
      return "TWITCH";
    case "facebook":
      return "FACEBOOK";
    case "instagram":
      return "INSTAGRAM";
    default:
      return "MEDIA";
  }
}

export function platformBrandColor(platform: string): string {
  switch (platform.toLowerCase()) {
    case "youtube":
      return "#FF0000";
    case "twitch":
      return "#9146FF";
    case "facebook":
      return "#1877F2";
    case "instagram":
      return "#E1306C";
    default:
      return "var(--accent)";
  }
}
