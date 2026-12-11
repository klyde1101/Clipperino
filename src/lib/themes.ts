import type { AppSettings, ThemeMode } from "../types";

export interface ThemePalette {
  canvas: string;
  surface: string;
  elevated: string;
  subtle: string;
  borderHairline: string;
  borderStrong: string;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  accent: string;
  accentHover: string;
  accentSoft: string;
  accentFg: string;
}

export interface ThemePresetDefinition {
  id: string;
  name: string;
  swatchAccent: string;
  swatchDarkBg: string;
  dark: {
    canvas: string;
    surface: string;
    accent: string;
  };
  light: {
    canvas: string;
    surface: string;
    accent: string;
  };
}

export const THEME_PRESETS: ThemePresetDefinition[] = [
  {
    id: "swiss-vermilion",
    name: "VERMILION",
    swatchAccent: "#FF4522",
    swatchDarkBg: "#0E0E0E",
    dark: { canvas: "#0E0E0E", surface: "#171717", accent: "#FF4522" },
    light: { canvas: "#F4F3EF", surface: "#FFFFFF", accent: "#FF4522" },
  },
  {
    id: "zurich-cobalt",
    name: "COBALT",
    swatchAccent: "#2563EB",
    swatchDarkBg: "#0B0F19",
    dark: { canvas: "#0B0F19", surface: "#121826", accent: "#3B82F6" },
    light: { canvas: "#F0F4FA", surface: "#FFFFFF", accent: "#2563EB" },
  },
  {
    id: "alpine-emerald",
    name: "EMERALD",
    swatchAccent: "#10B981",
    swatchDarkBg: "#0A110E",
    dark: { canvas: "#0A110E", surface: "#121C18", accent: "#10B981" },
    light: { canvas: "#EFF6F2", surface: "#FFFFFF", accent: "#059669" },
  },
  {
    id: "amber-signal",
    name: "AMBER",
    swatchAccent: "#F59E0B",
    swatchDarkBg: "#12100C",
    dark: { canvas: "#12100C", surface: "#1C1914", accent: "#F59E0B" },
    light: { canvas: "#F7F3EA", surface: "#FFFFFF", accent: "#D97706" },
  },
  {
    id: "ultraviolet",
    name: "VIOLET",
    swatchAccent: "#8B5CF6",
    swatchDarkBg: "#0F0C16",
    dark: { canvas: "#0F0C16", surface: "#181322", accent: "#8B5CF6" },
    light: { canvas: "#F4F1FA", surface: "#FFFFFF", accent: "#7C3AED" },
  },
  {
    id: "monochrome",
    name: "MONO",
    swatchAccent: "#D4D4CE",
    swatchDarkBg: "#0A0A0A",
    dark: { canvas: "#0A0A0A", surface: "#161616", accent: "#E8E8E3" },
    light: { canvas: "#F4F4F4", surface: "#FFFFFF", accent: "#141414" },
  },
];

function parseHex(hex: string): [number, number, number] {
  const clean = hex.replace(/^#/, "");
  if (clean.length !== 6) return [14, 14, 14];
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) {
    return [14, 14, 14];
  }
  return [r, g, b];
}

function toHex(r: number, g: number, b: number): string {
  const clamp = (n: number) => Math.max(0, Math.min(255, Math.round(n)));
  return (
    "#" +
    [clamp(r), clamp(g), clamp(b)]
      .map((n) => n.toString(16).padStart(2, "0"))
      .join("")
      .toUpperCase()
  );
}

function mixHex(a: string, b: string, weightB: number): string {
  const [ar, ag, ab] = parseHex(a);
  const [br, bg, bb] = parseHex(b);
  const w = Math.max(0, Math.min(1, weightB));
  return toHex(
    ar * (1 - w) + br * w,
    ag * (1 - w) + bg * w,
    ab * (1 - w) + bb * w
  );
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = parseHex(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function getContrastText(hex: string): string {
  return relativeLuminance(hex) > 0.44 ? "#111111" : "#FFFFFF";
}

function derivePalette(
  canvas: string,
  surface: string,
  accent: string
): ThemePalette {
  const isLightCanvas = relativeLuminance(canvas) > 0.42;
  const [ar, ag, ab] = parseHex(accent);

  if (isLightCanvas) {
    return {
      canvas,
      surface,
      elevated: mixHex(canvas, "#000000", 0.06),
      subtle: mixHex(canvas, "#FFFFFF", 0.45),
      borderHairline: mixHex(canvas, "#000000", 0.14),
      borderStrong: mixHex(canvas, "#000000", 0.28),
      textPrimary: "#111111",
      textSecondary: "#52524D",
      textMuted: "#7E7D76",
      accent,
      accentHover: mixHex(accent, "#000000", 0.12),
      accentSoft: `rgba(${ar}, ${ag}, ${ab}, 0.10)`,
      accentFg: getContrastText(accent),
    };
  }

  return {
    canvas,
    surface,
    elevated: mixHex(surface, "#FFFFFF", 0.06),
    subtle: mixHex(canvas, surface, 0.5),
    borderHairline: mixHex(surface, "#FFFFFF", 0.10),
    borderStrong: mixHex(surface, "#FFFFFF", 0.22),
    textPrimary: "#F4F4F0",
    textSecondary: "#A3A39D",
    textMuted: "#6F6F68",
    accent,
    accentHover: mixHex(accent, "#000000", 0.12),
    accentSoft: `rgba(${ar}, ${ag}, ${ab}, 0.13)`,
    accentFg: getContrastText(accent),
  };
}

export function resolveThemePalette(settings: AppSettings): ThemePalette {
  const mode: ThemeMode = settings.theme === "light" ? "light" : "dark";

  if (settings.colorPreset === "custom") {
    return derivePalette(
      settings.customCanvas || "#0E0E0E",
      settings.customSurface || "#171717",
      settings.customAccent || "#FF4522"
    );
  }

  const preset =
    THEME_PRESETS.find((p) => p.id === settings.colorPreset) ??
    THEME_PRESETS[0];
  const base = mode === "light" ? preset.light : preset.dark;
  return derivePalette(base.canvas, base.surface, base.accent);
}

export function applyThemeToDocument(settings: AppSettings): void {
  const root = document.documentElement;
  const palette = resolveThemePalette(settings);
  const isLightBg = relativeLuminance(palette.canvas) > 0.42;

  if (isLightBg) {
    root.classList.add("light");
    root.classList.remove("dark");
  } else {
    root.classList.add("dark");
    root.classList.remove("light");
  }

  root.style.setProperty("--bg-canvas", palette.canvas);
  root.style.setProperty("--bg-surface", palette.surface);
  root.style.setProperty("--bg-elevated", palette.elevated);
  root.style.setProperty("--bg-subtle", palette.subtle);
  root.style.setProperty("--border-hairline", palette.borderHairline);
  root.style.setProperty("--border-strong", palette.borderStrong);
  root.style.setProperty("--text-primary", palette.textPrimary);
  root.style.setProperty("--text-secondary", palette.textSecondary);
  root.style.setProperty("--text-muted", palette.textMuted);
  root.style.setProperty("--accent", palette.accent);
  root.style.setProperty("--accent-hover", palette.accentHover);
  root.style.setProperty("--accent-soft", palette.accentSoft);
  root.style.setProperty("--accent-fg", palette.accentFg);
}

export function getPresetBaseColors(
  presetId: string,
  mode: ThemeMode
): { canvas: string; surface: string; accent: string } {
  const preset =
    THEME_PRESETS.find((p) => p.id === presetId) ?? THEME_PRESETS[0];
  return mode === "light" ? preset.light : preset.dark;
}
