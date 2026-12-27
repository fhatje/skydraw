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
 * Renders Excalidraw-grade 2-pass hand-drawn highlights:
 * - Dark surfaces: optical multi-pass SVG neon glow + secondary sketch pass + hot white filament core (zero black smog)
 * - Light surfaces: crisp white paper halo + deep saturated 2-pass fountain/marker ink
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

  const renderTwoPassShape = (
    primaryPath: string,
    secondaryPath: string,
    len: number,
    width: number,
    bboxPad?: { x: number; y: number; w: number; h: number },
    extraDelay = 0
  ) => {
    const primaryStyle = {
      "--sw-path-len": `${len}`,
      "--sw-dur": "500ms",
      "--sw-delay": `${delay + extraDelay}ms`,
    } as CSSProperties;

    const secondaryStyle = {
      "--sw-path-len": `${len}`,
      "--sw-dur": "480ms",
      "--sw-delay": `${delay + extraDelay + 75}ms`,
    } as CSSProperties;

    if (isLight) {
      return (
        <>
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.contrastHalo}
            strokeWidth={width + 4.5}
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity={0.9}
            className="sw-draw"
            style={{ ...primaryStyle, filter: "blur(1.3px)" }}
          />
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.neon}
            strokeWidth={width}
            strokeLinecap="round"
            strokeLinejoin="round"
            className="sw-draw"
            style={primaryStyle}
          />
          <path
            d={secondaryPath}
            fill="none"
            stroke={palette.neon}
            strokeWidth={width * 0.52}
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity={0.58}
            className="sw-draw"
            style={secondaryStyle}
          />
        </>
      );
    }

    const filteredPrimary = (
      <path
        d={primaryPath}
        fill="none"
        stroke={palette.neon}
        strokeWidth={width}
        strokeLinecap="round"
        strokeLinejoin="round"
        className="sw-draw"
        style={primaryStyle}
      />
    );

    return (
      <>
        {/* 1) Primary Excalidraw path with optical multi-pass SVG neon glow */}
        {bboxPad ? (
          <g filter={`url(#${palette.svgFilterId})`}>
            <rect
              x={bboxPad.x}
              y={bboxPad.y}
              width={bboxPad.w}
              height={bboxPad.h}
              fill="rgba(0,0,0,0)"
            />
            {filteredPrimary}
          </g>
        ) : (
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.neon}
            strokeWidth={width}
            strokeLinecap="round"
            strokeLinejoin="round"
            filter={`url(#${palette.svgFilterId})`}
            className="sw-draw"
            style={primaryStyle}
          />
        )}

        {/* 2) Delicate secondary Excalidraw hand-drawn sketch pass */}
        <path
          d={secondaryPath}
          fill="none"
          stroke={palette.neon}
          strokeWidth={width * 0.52}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={0.64}
          className="sw-draw"
          style={secondaryStyle}
        />

        {/* 3) Crisp hot white inner filament core */}
        <path
          d={primaryPath}
          fill="none"
          stroke={palette.core}
          strokeWidth={Math.max(1.2, width * 0.28)}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={0.92}
          className="sw-draw"
          style={primaryStyle}
        />
      </>
    );
  };

  if (annotation.shape === "underline") {
    const ul = sketchUnderline(rect, annotation.id);
    const padBox = {
      x: rect.x - 24,
      y: rect.y + rect.h - 24,
      w: rect.w + 48,
      h: 64,
    };
    return (
      <g>
        {renderTwoPassShape(ul.primaryPath, ul.secondaryPath, ul.length, 4.8, padBox)}
      </g>
    );
  }

  if (annotation.shape === "box") {
    const box = sketchBox(rect, annotation.id);
    return (
      <g>{renderTwoPassShape(box.primaryPath, box.secondaryPath, box.length, 4.4)}</g>
    );
  }

  // Default & circle: silky C¹ 2-pass Excalidraw ellipse
  const circle = sketchCircle(rect, annotation.id);
  return (
    <g>
      {renderTwoPassShape(circle.primaryPath, circle.secondaryPath, circle.length, 4.5)}
    </g>
  );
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

  const writeDur = Math.min(320, Math.max(190, annotation.label.length * 13));
  const fallbackLeft = Math.max(24, Math.min(viewport.width - 300, rect.x));
  const style = (
    labelRectOverride
      ? {
          left: `${labelRectOverride.x}px`,
          top: `${labelRectOverride.y}px`,
          maxWidth: `${Math.min(280, Math.max(110, viewport.width - labelRectOverride.x - 16))}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform: "rotate(-1.6deg)",
          "--sw-delay": `${order * 140 + 200}ms`,
          "--sw-write-dur": `${writeDur}ms`,
        }
      : {
          left: `${fallbackLeft}px`,
          top: `${Math.max(24, rect.y - 38)}px`,
          maxWidth: `${Math.min(280, Math.max(110, viewport.width - fallbackLeft - 16))}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform: "rotate(-1.6deg)",
          "--sw-delay": `${order * 140 + 200}ms`,
          "--sw-write-dur": `${writeDur}ms`,
        }
  ) as CSSProperties;

  return (
    <div
      className={`sw-handwrite sw-marker-display ${backdropClass} pointer-events-none absolute max-w-[280px] overflow-visible break-words text-[27px] leading-tight`}
      style={style}
    >
      {annotation.label}
    </div>
  );
}
