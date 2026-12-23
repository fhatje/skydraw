import type { CSSProperties } from "react";

import { toPixelRect, type ViewportSize } from "@/lib/coords";
import { getPalette } from "@/lib/palette";
import { sketchBox, sketchCircle, sketchUnderline } from "@/lib/sketch";
import type { HighlightAnnotation, SurfaceTone } from "@/schema/annotations";

interface Props {
  annotation: HighlightAnnotation;
  viewport: ViewportSize;
  order?: number;
  surfaceTone?: SurfaceTone;
}

/**
 * Renders organic hand-drawn marker highlights (fluorescent on dark surfaces, deep ink on light surfaces):
 * - `circle`: hand-sketched overlapping marker loop around a formula or checkbox
 * - `box`: loose hand-drawn marker frame
 * - `underline`: expressive double-stroke underline
 */
export function HighlightOverlay({
  annotation,
  viewport,
  order = 0,
  surfaceTone = "dark",
}: Props) {
  const rect = toPixelRect(annotation.rect, viewport);
  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const delay = order * 150;

  const renderStroke = (d: string, len: number, width: number, extraDelay = 0) => {
    const style = {
      "--sw-path-len": `${len}`,
      "--sw-dur": "520ms",
      "--sw-delay": `${delay + extraDelay}ms`,
    } as CSSProperties;

    return (
      <>
        <path
          d={d}
          fill="none"
          stroke={palette.contrastHalo}
          strokeWidth={width + (isLight ? 4.5 : 7.5)}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={isLight ? 0.88 : 0.4}
          className="sw-draw"
          style={{ ...style, filter: isLight ? "blur(1.4px)" : "blur(3px)" }}
        />
        <path
          d={d}
          fill="none"
          stroke={palette.glowSoft}
          strokeWidth={width + (isLight ? 3.5 : 9)}
          strokeLinecap="round"
          strokeLinejoin="round"
          className="sw-draw"
          style={style}
        />
        <path
          d={d}
          fill="none"
          stroke={palette.neon}
          strokeWidth={width}
          strokeLinecap="round"
          strokeLinejoin="round"
          className="sw-draw"
          style={{ ...style, filter: palette.svgGlowFilter }}
        />
        <path
          d={d}
          fill="none"
          stroke={palette.core}
          strokeWidth={Math.max(1.4, width * 0.28)}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={isLight ? 0.34 : 0.8}
          className="sw-draw"
          style={style}
        />
      </>
    );
  };

  if (annotation.shape === "underline") {
    const ul = sketchUnderline(rect, annotation.id);
    return (
      <g>
        {renderStroke(ul.primaryPath, ul.length, 5.2, 0)}
        {renderStroke(ul.secondaryPath, ul.length, 3.2, 160)}
      </g>
    );
  }

  if (annotation.shape === "box") {
    const box = sketchBox(rect, annotation.id);
    return <g>{renderStroke(box.path, box.length, 4.8)}</g>;
  }

  // Default & circle: organic hand-circled marker loop
  const circle = sketchCircle(rect, annotation.id);
  return <g>{renderStroke(circle.path, circle.length, 5.0)}</g>;
}

interface HighlightLabelProps extends Props {
  labelRectOverride?: { x: number; y: number; w: number; h: number };
}

/**
 * Floating fluorescent handwritten note perched near a highlighted area (collision-free).
 */
export function HighlightLabel({
  annotation,
  viewport,
  order = 0,
  labelRectOverride,
  surfaceTone = "dark",
}: HighlightLabelProps) {
  if (!annotation.label) return null;
  const rect = toPixelRect(annotation.rect, viewport);
  const palette = getPalette(annotation.color, surfaceTone);
  const backdropClass =
    surfaceTone === "light"
      ? "sw-letter-backdrop-light"
      : "sw-letter-backdrop";

  const writeDur = Math.min(340, Math.max(190, annotation.label.length * 14));
  const style = (
    labelRectOverride
      ? {
          left: `${labelRectOverride.x}px`,
          top: `${labelRectOverride.y}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform: "rotate(-1.6deg)",
          "--sw-delay": `${order * 140 + 200}ms`,
          "--sw-write-dur": `${writeDur}ms`,
        }
      : {
          left: `${Math.max(24, Math.min(viewport.width - 200, rect.x))}px`,
          top: `${Math.max(24, rect.y - 38)}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform: "rotate(-1.6deg)",
          "--sw-delay": `${order * 140 + 200}ms`,
          "--sw-write-dur": `${writeDur}ms`,
        }
  ) as CSSProperties;

  return (
    <div
      className={`sw-handwrite sw-marker-display ${backdropClass} pointer-events-none absolute overflow-visible whitespace-nowrap text-[27px] leading-none`}
      style={style}
    >
      {annotation.label}
    </div>
  );
}
