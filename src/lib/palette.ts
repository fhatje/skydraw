import type { AnnotationColor, SurfaceTone } from "@/schema/annotations";

/**
 * Adaptive Lightboard / Paper-Ink marker palette.
 * - On `"dark"` surfaces: multi-stage physical neon-tube ink (hot white-tinted filament core +
 *   hyper-saturated electric corona + lush glassboard bloom, zero murky black fog).
 * - On `"light"` surfaces: deep, saturated fountain/marker inks paired with a crisp white paper halo
 *   (eliminates black "soot cloud" shadows on white PDFs & web portals).
 */
export interface MarkerPalette {
  ink: string;
  neon: string;
  core: string;
  glow: string;
  glowOuter: string;
  glowSoft: string;
  contrastHalo: string;
  textShadow: string;
  mathBoxGlow: string;
  mathSvgGlow: string;
  svgGlowFilter: string;
  svgFilterId: string;
}

export const ANNOTATION_COLORS: readonly AnnotationColor[] = [
  "amber",
  "cyan",
  "coral",
  "emerald",
  "violet",
] as const;

function makeNeonTextShadow(
  neon: string,
  glow: string,
  glowOuter: string
): string {
  return [
    "0 0 2px rgba(255, 255, 255, 0.96)",
    `0 0 7px ${neon}`,
    `0 0 15px ${neon}`,
    `0 0 28px ${glow}`,
    `0 0 46px ${glowOuter}`,
    "0 1px 2px rgba(0, 0, 0, 0.45)",
  ].join(", ");
}

function makeNeonMathBoxGlow(
  neon: string,
  glow: string,
  glowOuter: string
): string {
  return [
    "0 0 2px rgba(255, 255, 255, 0.95)",
    `0 0 7px ${neon}`,
    `0 0 16px ${glow}`,
    `0 0 28px ${glowOuter}`,
  ].join(", ");
}

function makeNeonMathSvgGlow(neon: string, glow: string): string {
  return [
    "drop-shadow(0 0 1.5px rgba(255, 255, 255, 0.95))",
    `drop-shadow(0 0 5px ${neon})`,
    `drop-shadow(0 0 12px ${glow})`,
  ].join(" ");
}

function makeLightTextShadow(): string {
  return [
    "0 0 4px rgba(255, 255, 255, 0.98)",
    "0 0 10px rgba(255, 255, 255, 0.92)",
    "0 1px 2px rgba(255, 255, 255, 0.85)",
  ].join(", ");
}

export const PALETTES_DARK: Record<AnnotationColor, MarkerPalette> = {
  amber: {
    ink: "#fffef2",
    neon: "#ffe135",
    core: "#ffffff",
    glow: "rgba(255, 200, 15, 0.88)",
    glowOuter: "rgba(255, 154, 0, 0.48)",
    glowSoft: "rgba(255, 212, 24, 0.38)",
    contrastHalo: "rgba(4, 8, 18, 0.0)",
    textShadow: makeNeonTextShadow(
      "#ffe135",
      "rgba(255, 200, 15, 0.88)",
      "rgba(255, 154, 0, 0.48)"
    ),
    mathBoxGlow: makeNeonMathBoxGlow(
      "#ffe135",
      "rgba(255, 200, 15, 0.88)",
      "rgba(255, 154, 0, 0.48)"
    ),
    mathSvgGlow: makeNeonMathSvgGlow("#ffe135", "rgba(255, 200, 15, 0.88)"),
    svgGlowFilter:
      "drop-shadow(0 0 4px rgba(255, 225, 53, 0.95)) drop-shadow(0 0 12px rgba(255, 188, 0, 0.72))",
    svgFilterId: "sw-neon-amber",
  },
  cyan: {
    ink: "#f0ffff",
    neon: "#1cf2ff",
    core: "#ffffff",
    glow: "rgba(0, 218, 255, 0.88)",
    glowOuter: "rgba(0, 162, 255, 0.48)",
    glowSoft: "rgba(28, 242, 255, 0.38)",
    contrastHalo: "rgba(4, 10, 22, 0.0)",
    textShadow: makeNeonTextShadow(
      "#1cf2ff",
      "rgba(0, 218, 255, 0.88)",
      "rgba(0, 162, 255, 0.48)"
    ),
    mathBoxGlow: makeNeonMathBoxGlow(
      "#1cf2ff",
      "rgba(0, 218, 255, 0.88)",
      "rgba(0, 162, 255, 0.48)"
    ),
    mathSvgGlow: makeNeonMathSvgGlow("#1cf2ff", "rgba(0, 218, 255, 0.88)"),
    svgGlowFilter:
      "drop-shadow(0 0 4px rgba(28, 242, 255, 0.95)) drop-shadow(0 0 12px rgba(0, 204, 255, 0.74))",
    svgFilterId: "sw-neon-cyan",
  },
  coral: {
    ink: "#fff0fb",
    neon: "#ff47d1",
    core: "#ffffff",
    glow: "rgba(255, 36, 188, 0.88)",
    glowOuter: "rgba(235, 16, 156, 0.48)",
    glowSoft: "rgba(255, 71, 209, 0.38)",
    contrastHalo: "rgba(10, 5, 18, 0.0)",
    textShadow: makeNeonTextShadow(
      "#ff47d1",
      "rgba(255, 36, 188, 0.88)",
      "rgba(235, 16, 156, 0.48)"
    ),
    mathBoxGlow: makeNeonMathBoxGlow(
      "#ff47d1",
      "rgba(255, 36, 188, 0.88)",
      "rgba(235, 16, 156, 0.48)"
    ),
    mathSvgGlow: makeNeonMathSvgGlow("#ff47d1", "rgba(255, 36, 188, 0.88)"),
    svgGlowFilter:
      "drop-shadow(0 0 4px rgba(255, 71, 209, 0.95)) drop-shadow(0 0 12px rgba(255, 24, 172, 0.72))",
    svgFilterId: "sw-neon-coral",
  },
  emerald: {
    ink: "#ecfff4",
    neon: "#2cff88",
    core: "#ffffff",
    glow: "rgba(16, 238, 122, 0.88)",
    glowOuter: "rgba(0, 196, 98, 0.46)",
    glowSoft: "rgba(44, 255, 136, 0.38)",
    contrastHalo: "rgba(4, 12, 12, 0.0)",
    textShadow: makeNeonTextShadow(
      "#2cff88",
      "rgba(16, 238, 122, 0.88)",
      "rgba(0, 196, 98, 0.46)"
    ),
    mathBoxGlow: makeNeonMathBoxGlow(
      "#2cff88",
      "rgba(16, 238, 122, 0.88)",
      "rgba(0, 196, 98, 0.46)"
    ),
    mathSvgGlow: makeNeonMathSvgGlow("#2cff88", "rgba(16, 238, 122, 0.88)"),
    svgGlowFilter:
      "drop-shadow(0 0 4px rgba(44, 255, 136, 0.95)) drop-shadow(0 0 12px rgba(0, 224, 108, 0.72))",
    svgFilterId: "sw-neon-emerald",
  },
  violet: {
    ink: "#f7efff",
    neon: "#c674ff",
    core: "#ffffff",
    glow: "rgba(182, 86, 255, 0.90)",
    glowOuter: "rgba(142, 48, 245, 0.48)",
    glowSoft: "rgba(198, 116, 255, 0.38)",
    contrastHalo: "rgba(8, 5, 20, 0.0)",
    textShadow: makeNeonTextShadow(
      "#c674ff",
      "rgba(182, 86, 255, 0.90)",
      "rgba(142, 48, 245, 0.48)"
    ),
    mathBoxGlow: makeNeonMathBoxGlow(
      "#c674ff",
      "rgba(182, 86, 255, 0.90)",
      "rgba(142, 48, 245, 0.48)"
    ),
    mathSvgGlow: makeNeonMathSvgGlow("#c674ff", "rgba(182, 86, 255, 0.90)"),
    svgGlowFilter:
      "drop-shadow(0 0 4px rgba(198, 116, 255, 0.95)) drop-shadow(0 0 12px rgba(164, 68, 255, 0.74))",
    svgFilterId: "sw-neon-violet",
  },
};

export const PALETTES_LIGHT: Record<AnnotationColor, MarkerPalette> = {
  amber: {
    ink: "#78350f",
    neon: "#b45309",
    core: "#92400e",
    glow: "rgba(180, 83, 9, 0.24)",
    glowOuter: "rgba(217, 119, 6, 0.14)",
    glowSoft: "rgba(245, 158, 11, 0.22)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    mathBoxGlow: "none",
    mathSvgGlow: "none",
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(120, 53, 15, 0.28))",
    svgFilterId: "sw-neon-amber",
  },
  cyan: {
    ink: "#0c3c72",
    neon: "#0b4a8b",
    core: "#083463",
    glow: "rgba(11, 74, 139, 0.24)",
    glowOuter: "rgba(14, 116, 144, 0.14)",
    glowSoft: "rgba(14, 116, 144, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    mathBoxGlow: "none",
    mathSvgGlow: "none",
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(11, 74, 139, 0.28))",
    svgFilterId: "sw-neon-cyan",
  },
  coral: {
    ink: "#881337",
    neon: "#be123c",
    core: "#9f1239",
    glow: "rgba(190, 18, 60, 0.24)",
    glowOuter: "rgba(225, 29, 72, 0.14)",
    glowSoft: "rgba(244, 63, 94, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    mathBoxGlow: "none",
    mathSvgGlow: "none",
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(190, 18, 60, 0.28))",
    svgFilterId: "sw-neon-coral",
  },
  emerald: {
    ink: "#064e3b",
    neon: "#065f46",
    core: "#047857",
    glow: "rgba(6, 95, 70, 0.24)",
    glowOuter: "rgba(5, 150, 105, 0.14)",
    glowSoft: "rgba(16, 185, 129, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    mathBoxGlow: "none",
    mathSvgGlow: "none",
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(6, 95, 70, 0.28))",
    svgFilterId: "sw-neon-emerald",
  },
  violet: {
    ink: "#3b0764",
    neon: "#5b21b6",
    core: "#4c1d95",
    glow: "rgba(91, 33, 182, 0.24)",
    glowOuter: "rgba(124, 58, 237, 0.14)",
    glowSoft: "rgba(139, 92, 246, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    mathBoxGlow: "none",
    mathSvgGlow: "none",
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(91, 33, 182, 0.28))",
    svgFilterId: "sw-neon-violet",
  },
};

export const PALETTES = PALETTES_DARK;

export function getPalette(
  color?: AnnotationColor,
  tone: SurfaceTone = "dark"
): MarkerPalette {
  const table = tone === "light" ? PALETTES_LIGHT : PALETTES_DARK;
  return table[color ?? "cyan"];
}
