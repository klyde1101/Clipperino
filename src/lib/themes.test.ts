import test from "node:test";
import assert from "node:assert/strict";
import {
  THEME_PRESETS,
  getContrastText,
  getPresetBaseColors,
  resolveThemePalette,
} from "./themes.ts";
import type { AppSettings } from "../types.ts";

function sampleSettings(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    outputDir: "C:\\Downloads\\Clipperino",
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
    shortcuts: {
      openSettings: "Ctrl+,",
      toggleTheme: "Ctrl+Shift+T",
      focusUrl: "Ctrl+L",
      pasteAndAnalyze: "Ctrl+Shift+V",
      startDownload: "Ctrl+Enter",
    },
    autoCheckUpdates: true,
    autoInstallUpdates: false,
    maxFileSizeGb: 8,
    safeHostPacing: true,
    ...overrides,
  };
}

test("getContrastText picks dark text on bright accents and white on dark accents", () => {
  assert.equal(getContrastText("#FFFFFF"), "#111111");
  assert.equal(getContrastText("#E8E8E3"), "#111111");
  assert.equal(getContrastText("#0E0E0E"), "#FFFFFF");
  assert.equal(getContrastText("#2563EB"), "#FFFFFF");
});

test("getPresetBaseColors resolves known presets and falls back to default", () => {
  assert.equal(THEME_PRESETS.length, 6);
  const cobaltLight = getPresetBaseColors("zurich-cobalt", "light");
  assert.equal(cobaltLight.accent, "#2563EB");
  assert.equal(cobaltLight.surface, "#FFFFFF");

  const fallback = getPresetBaseColors("nonexistent-preset", "dark");
  assert.equal(fallback.accent, "#FF4522");
});

test("resolveThemePalette adapts text and hairlines for custom dark and light canvases", () => {
  const customLight = resolveThemePalette(
    sampleSettings({
      colorPreset: "custom",
      customCanvas: "#F8F8F6",
      customSurface: "#FFFFFF",
      customAccent: "#FACC15",
    })
  );
  assert.equal(customLight.textPrimary, "#111111");
  assert.equal(customLight.accentFg, "#111111");

  const customDark = resolveThemePalette(
    sampleSettings({
      colorPreset: "custom",
      customCanvas: "#0A0A0A",
      customSurface: "#161616",
      customAccent: "#8B5CF6",
    })
  );
  assert.equal(customDark.textPrimary, "#F4F4F0");
  assert.equal(customDark.accentFg, "#FFFFFF");
});
