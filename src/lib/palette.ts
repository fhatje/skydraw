import type { AnnotationColor, SurfaceTone } from "@/schema/annotations";

/**
 * Adaptive Lightboard / Paper-Ink marker palette.
 * - On `"dark"` surfaces: radiant fluorescent neon ink paired with a velvety dark letter halo.
 * - On `"light"` surfaces: deep, saturated fountain/marker inks paired with a crisp white paper halo
 *   (eliminates black "soot cloud" shadows on white PDFs & web portals).
 */
export interface MarkerPalette {
  ink: string;
  neon: string;
  core: string;
  glow: string;
  glowSoft: string;
  contrastHalo: string;
  textShadow: string;
  svgGlowFilter: string;
}

function makeTextGlow(core: string, neon: string, glow: string): string {
  return [
    `0 0 5px ${core}`,
    `0 0 14px ${neon}`,
    `0 0 28px ${glow}`,
    "0 1px 7px rgba(2, 5, 14, 0.68)",
  ].join(", ");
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
    ink: "#fff8c7",
    neon: "#ffe853",
    core: "#ffffff",
    glow: "rgba(255, 200, 0, 0.90)",
    glowSoft: "rgba(255, 204, 0, 0.36)",
    contrastHalo: "rgba(4, 8, 18, 0.44)",
    textShadow: makeTextGlow(
      "rgba(255, 253, 218, 0.95)",
      "rgba(255, 224, 54, 0.95)",
      "rgba(255, 174, 0, 0.72)"
    ),
    svgGlowFilter:
      "drop-shadow(0 0 6px rgba(2, 5, 14, 0.65)) drop-shadow(0 0 7px rgba(255, 232, 83, 0.96)) drop-shadow(0 0 18px rgba(255, 180, 0, 0.68))",
  },
  cyan: {
    ink: "#dcfeff",
    neon: "#38f8ff",
    core: "#ffffff",
    glow: "rgba(0, 228, 255, 0.90)",
    glowSoft: "rgba(0, 228, 255, 0.36)",
    contrastHalo: "rgba(4, 10, 22, 0.44)",
    textShadow: makeTextGlow(
      "rgba(222, 254, 255, 0.95)",
      "rgba(56, 248, 255, 0.95)",
      "rgba(0, 198, 255, 0.74)"
    ),
    svgGlowFilter:
      "drop-shadow(0 0 6px rgba(2, 5, 14, 0.65)) drop-shadow(0 0 7px rgba(56, 248, 255, 0.96)) drop-shadow(0 0 18px rgba(0, 204, 255, 0.70))",
  },
  coral: {
    ink: "#ffdef8",
    neon: "#ff66e0",
    core: "#ffffff",
    glow: "rgba(255, 48, 196, 0.90)",
    glowSoft: "rgba(255, 48, 196, 0.36)",
    contrastHalo: "rgba(10, 5, 18, 0.46)",
    textShadow: makeTextGlow(
      "rgba(255, 226, 250, 0.95)",
      "rgba(255, 92, 222, 0.95)",
      "rgba(255, 26, 175, 0.72)"
    ),
    svgGlowFilter:
      "drop-shadow(0 0 6px rgba(2, 5, 14, 0.65)) drop-shadow(0 0 7px rgba(255, 102, 224, 0.96)) drop-shadow(0 0 18px rgba(255, 20, 165, 0.68))",
  },
  emerald: {
    ink: "#daffe9",
    neon: "#5cff9d",
    core: "#ffffff",
    glow: "rgba(18, 245, 124, 0.90)",
    glowSoft: "rgba(18, 245, 124, 0.36)",
    contrastHalo: "rgba(4, 12, 12, 0.44)",
    textShadow: makeTextGlow(
      "rgba(220, 255, 236, 0.95)",
      "rgba(88, 255, 156, 0.95)",
      "rgba(0, 230, 108, 0.72)"
    ),
    svgGlowFilter:
      "drop-shadow(0 0 6px rgba(2, 5, 14, 0.65)) drop-shadow(0 0 7px rgba(92, 255, 157, 0.96)) drop-shadow(0 0 18px rgba(0, 230, 108, 0.68))",
  },
  violet: {
    ink: "#f2e0ff",
    neon: "#d89cff",
    core: "#ffffff",
    glow: "rgba(188, 104, 255, 0.92)",
    glowSoft: "rgba(188, 104, 255, 0.36)",
    contrastHalo: "rgba(8, 5, 20, 0.46)",
    textShadow: makeTextGlow(
      "rgba(244, 228, 255, 0.95)",
      "rgba(216, 156, 255, 0.95)",
      "rgba(168, 72, 255, 0.74)"
    ),
    svgGlowFilter:
      "drop-shadow(0 0 6px rgba(2, 5, 14, 0.65)) drop-shadow(0 0 7px rgba(216, 156, 255, 0.96)) drop-shadow(0 0 18px rgba(164, 68, 255, 0.72))",
  },
};

export const PALETTES_LIGHT: Record<AnnotationColor, MarkerPalette> = {
  amber: {
    ink: "#78350f",
    neon: "#b45309",
    core: "#92400e",
    glow: "rgba(180, 83, 9, 0.24)",
    glowSoft: "rgba(245, 158, 11, 0.22)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(120, 53, 15, 0.28))",
  },
  cyan: {
    ink: "#0c3c72",
    neon: "#0b4a8b",
    core: "#083463",
    glow: "rgba(11, 74, 139, 0.24)",
    glowSoft: "rgba(14, 116, 144, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(11, 74, 139, 0.28))",
  },
  coral: {
    ink: "#881337",
    neon: "#be123c",
    core: "#9f1239",
    glow: "rgba(190, 18, 60, 0.24)",
    glowSoft: "rgba(244, 63, 94, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(190, 18, 60, 0.28))",
  },
  emerald: {
    ink: "#064e3b",
    neon: "#065f46",
    core: "#047857",
    glow: "rgba(6, 95, 70, 0.24)",
    glowSoft: "rgba(16, 185, 129, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(6, 95, 70, 0.28))",
  },
  violet: {
    ink: "#3b0764",
    neon: "#5b21b6",
    core: "#4c1d95",
    glow: "rgba(91, 33, 182, 0.24)",
    glowSoft: "rgba(139, 92, 246, 0.18)",
    contrastHalo: "rgba(255, 255, 255, 0.94)",
    textShadow: makeLightTextShadow(),
    svgGlowFilter:
      "drop-shadow(0 0 3px rgba(255, 255, 255, 0.96)) drop-shadow(0 1px 2px rgba(91, 33, 182, 0.28))",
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
