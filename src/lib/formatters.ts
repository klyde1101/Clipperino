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

export type SupportedPlatform =
  | "youtube"
  | "twitch"
  | "facebook"
  | "instagram"
  | "tiktok"
  | "x"
  | "javguru"
  | "pornhub"
  | "xvideos"
  | "xhamster"
  | "spankbang"
  | "eporner"
  | "sulasok";

/**
 * Extracts and validates a supported media URL from raw text / clipboard.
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

    if (
      host === "tiktok.com" ||
      host === "m.tiktok.com" ||
      host === "vm.tiktok.com" ||
      host === "vt.tiktok.com" ||
      host.endsWith(".tiktok.com")
    ) {
      const path = parsed.pathname.toLowerCase();
      if (host === "vm.tiktok.com" || host === "vt.tiktok.com") {
        return path.length > 1
          ? { url: parsed.toString(), platform: "tiktok" }
          : null;
      }
      const segs = path.split("/").filter(Boolean);
      const isVideo =
        (segs.length >= 3 &&
          segs[0].startsWith("@") &&
          (segs[1] === "video" || segs[1] === "photo") &&
          segs[2].length > 0) ||
        (segs.length >= 2 && (segs[0] === "t" || segs[0] === "v"));
      return isVideo ? { url: parsed.toString(), platform: "tiktok" } : null;
    }

    if (
      host === "x.com" ||
      host === "mobile.x.com" ||
      host === "twitter.com" ||
      host === "mobile.twitter.com" ||
      host === "fxtwitter.com" ||
      host === "vxtwitter.com" ||
      host === "fixupx.com" ||
      host.endsWith(".x.com") ||
      host.endsWith(".twitter.com")
    ) {
      const segs = parsed.pathname.toLowerCase().split("/").filter(Boolean);
      const isStatus =
        (segs.length >= 3 &&
          (segs[1] === "status" || segs[1] === "statuses") &&
          /^\d+$/.test(segs[2])) ||
        (segs.length >= 4 &&
          segs[0] === "i" &&
          segs[1] === "web" &&
          segs[2] === "status" &&
          /^\d+$/.test(segs[3]));
      return isStatus ? { url: parsed.toString(), platform: "x" } : null;
    }

    if (host === "jav.guru" || host.endsWith(".jav.guru")) {
      const segs = parsed.pathname.toLowerCase().split("/").filter(Boolean);
      if (
        !parsed.searchParams.has("s") &&
        segs.length >= 1 &&
        /^\d+$/.test(segs[0])
      ) {
        return { url: parsed.toString(), platform: "javguru" };
      }
      return null;
    }

    if (
      host === "pornhub.com" ||
      host === "pornhubpremium.com" ||
      host.endsWith(".pornhub.com")
    ) {
      const path = parsed.pathname.toLowerCase();
      if (
        (path === "/view_video.php" && Boolean(parsed.searchParams.get("viewkey"))) ||
        path.startsWith("/embed/")
      ) {
        return { url: parsed.toString(), platform: "pornhub" };
      }
      return null;
    }

    if (host === "xvideos.com" || host.endsWith(".xvideos.com")) {
      const path = parsed.pathname.toLowerCase();
      if (
        path.startsWith("/video.") ||
        /^\/video\d+/.test(path) ||
        path.startsWith("/embedframe/")
      ) {
        return { url: parsed.toString(), platform: "xvideos" };
      }
      return null;
    }

    if (host === "xhamster.com" || host.endsWith(".xhamster.com")) {
      const path = parsed.pathname.toLowerCase();
      if (path.startsWith("/videos/") || path.startsWith("/embed/")) {
        return { url: parsed.toString(), platform: "xhamster" };
      }
      return null;
    }

    if (host === "spankbang.com" || host.endsWith(".spankbang.com")) {
      const segs = parsed.pathname.toLowerCase().split("/").filter(Boolean);
      if (segs.length >= 2 && (segs[1] === "video" || segs[1] === "embed")) {
        return { url: parsed.toString(), platform: "spankbang" };
      }
      return null;
    }

    if (host === "eporner.com" || host.endsWith(".eporner.com")) {
      const path = parsed.pathname.toLowerCase();
      if (
        path.startsWith("/video-") ||
        path.startsWith("/hd-porn/") ||
        path.startsWith("/embed/")
      ) {
        return { url: parsed.toString(), platform: "eporner" };
      }
      return null;
    }

    if (
      host === "sulasok.mom" ||
      host.endsWith(".sulasok.mom") ||
      host === "sulasokvid.icu" ||
      host.endsWith(".sulasokvid.icu") ||
      host === "sulasok.tv" ||
      host.endsWith(".sulasok.tv")
    ) {
      const path = parsed.pathname.toLowerCase().replace(/\/+$/, "");
      const hasId = Boolean(parsed.searchParams.get("id"));
      const hasSearch =
        parsed.searchParams.has("search") || (!hasId && parsed.searchParams.has("s"));
      const isListing =
        !path ||
        path === "/" ||
        path === "/search.php" ||
        path === "/categories.php" ||
        path === "/contact.php" ||
        path === "/dmca.php" ||
        path === "/2257.php" ||
        path === "/termsofservices.php" ||
        path.startsWith("/category/") ||
        path === "/category" ||
        path.startsWith("/tag/") ||
        path.startsWith("/tags/") ||
        path.startsWith("/actor/") ||
        path.startsWith("/actors/") ||
        path.startsWith("/search/") ||
        path === "/search" ||
        path.startsWith("/page/");
      if (!hasSearch && !isListing) {
        return { url: parsed.toString(), platform: "sulasok" };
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
    case "tiktok":
      return "TIKTOK";
    case "x":
      return "X";
    case "javguru":
      return "JAV.GURU";
    case "pornhub":
      return "PORNHUB";
    case "xvideos":
      return "XVIDEOS";
    case "xhamster":
      return "XHAMSTER";
    case "spankbang":
      return "SPANKBANG";
    case "eporner":
      return "EPORNER";
    case "sulasok":
      return "SULASOK";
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
    case "tiktok":
      return "#FF0050";
    case "x":
      return "#1D9BF0";
    case "javguru":
      return "#E11D48";
    case "pornhub":
      return "#FF9000";
    case "xvideos":
      return "#DE2600";
    case "xhamster":
      return "#E34449";
    case "spankbang":
      return "#FF6B00";
    case "eporner":
      return "#D61F3C";
    case "sulasok":
      return "#F43F5E";
    default:
      return "var(--accent)";
  }
}
