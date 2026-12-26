import type { CSSProperties, PointerEvent as ReactPointerEvent } from "react";

import {
  toPixelPoint,
  type PixelPoint,
  type ViewportSize,
} from "@/lib/coords";
import { getPalette } from "@/lib/palette";
import { sketchArrow } from "@/lib/sketch";
import type { ArrowAnnotation, SurfaceTone } from "@/schema/annotations";

interface Props {
  annotation: ArrowAnnotation;
  viewport: ViewportSize;
  order?: number;
  /** Live pixel override for the arrow tail when the user drags its label or linked note. */
  fromPxOverride?: PixelPoint;
  /** Optional snapped pixel override for the arrow tip (e.g. outer edge of a Highlight rect). */
  toPxOverride?: PixelPoint;
  /** Suppresses stroke draw-in animation while actively dragging for 60fps responsiveness. */
  isMoved?: boolean;
  /** Detected light/dark surface behind the overlay for adaptive ink contrast. */
  surfaceTone?: SurfaceTone;
}

/**
 * Renders an Excalidraw-grade 2-pass hand-drawn arrow:
 * - Dark surfaces: optical multi-pass SVG neon glow + delicate 2nd sketch pass + hot white filament core
 * - Light surfaces: crisp white paper halo + deep saturated 2-pass fountain/marker ink
 */
export function ArrowOverlay({
  annotation,
  viewport,
  order = 0,
  fromPxOverride,
  toPxOverride,
  isMoved = false,
  surfaceTone = "dark",
}: Props) {
  const from = fromPxOverride ?? toPixelPoint(annotation.from, viewport);
  const to = toPxOverride ?? toPixelPoint(annotation.to, viewport);
  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const thickness = annotation.thickness ?? 5.6;

  const geom = sketchArrow(from, to, annotation.curve ?? 0.2, annotation.id);
  const baseDelay = order * 150;
  const shaftDur = 440;
  const wingDelay = baseDelay + shaftDur - 70;

  const drawClass = isMoved ? "" : "sw-draw";

  const makeDrawStyle = (
    len: number,
    dur: number,
    delay: number
  ): CSSProperties | undefined =>
    isMoved
      ? undefined
      : ({
          "--sw-path-len": `${len}`,
          "--sw-dur": `${dur}ms`,
          "--sw-delay": `${delay}ms`,
        } as CSSProperties);

  const shaftStyle = makeDrawStyle(geom.shaftLength, shaftDur, baseDelay);
  const shaftSecStyle = makeDrawStyle(
    geom.shaftLength,
    shaftDur,
    baseDelay + 60
  );
  const wing1Style = makeDrawStyle(geom.wingLength, 180, wingDelay);
  const wing1SecStyle = makeDrawStyle(geom.wingLength, 180, wingDelay + 45);
  const wing2Style = makeDrawStyle(geom.wingLength, 180, wingDelay + 70);
  const wing2SecStyle = makeDrawStyle(geom.wingLength, 180, wingDelay + 110);

  // Zero-alpha bbox guard ensures objectBoundingBox SVG filters never clip horizontal/vertical arrows
  const padX = Math.min(from.x, to.x) - 36;
  const padY = Math.min(from.y, to.y) - 36;
  const padW = Math.max(72, Math.abs(to.x - from.x) + 72);
  const padH = Math.max(72, Math.abs(to.y - from.y) + 72);

  const renderStroke = (
    primaryPath: string,
    secondaryPath: string,
    primaryStyle: CSSProperties | undefined,
    secondaryStyle: CSSProperties | undefined,
    width: number
  ) => {
    if (isLight) {
      return (
        <>
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.contrastHalo}
            strokeWidth={width + 4.8}
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity={0.9}
            className={drawClass}
            style={{ ...primaryStyle, filter: "blur(1.4px)" }}
          />
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.neon}
            strokeWidth={width}
            strokeLinecap="round"
            strokeLinejoin="round"
            className={drawClass}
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
            className={drawClass}
            style={secondaryStyle}
          />
        </>
      );
    }

    return (
      <>
        {/* 1) Optical multi-pass neon primary stroke */}
        <g filter={`url(#${palette.svgFilterId})`}>
          <rect
            x={padX}
            y={padY}
            width={padW}
            height={padH}
            fill="rgba(0,0,0,0)"
          />
          <path
            d={primaryPath}
            fill="none"
            stroke={palette.neon}
            strokeWidth={width}
            strokeLinecap="round"
            strokeLinejoin="round"
            className={drawClass}
            style={primaryStyle}
          />
        </g>

        {/* 2) Delicate Excalidraw 2nd hand-drawn pass */}
        <path
          d={secondaryPath}
          fill="none"
          stroke={palette.neon}
          strokeWidth={width * 0.52}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={0.64}
          className={drawClass}
          style={secondaryStyle}
        />

        {/* 3) Crisp hot white inner filament core */}
        <path
          d={primaryPath}
          fill="none"
          stroke={palette.core}
          strokeWidth={Math.max(1.3, width * 0.28)}
          strokeLinecap="round"
          strokeLinejoin="round"
          opacity={0.92}
          className={drawClass}
          style={primaryStyle}
        />
      </>
    );
  };

  return (
    <g>
      {annotation.pulse_target && (
        <circle
          cx={to.x}
          cy={to.y}
          r={6}
          fill="none"
          stroke={palette.neon}
          strokeWidth={2.5}
          className="sw-pulse-ring"
          filter={isLight ? undefined : `url(#${palette.svgFilterId})`}
          style={isLight ? { filter: palette.svgGlowFilter } : undefined}
        />
      )}

      {renderStroke(
        geom.shaftPath,
        geom.shaftSecondaryPath,
        shaftStyle,
        shaftSecStyle,
        thickness
      )}
      {renderStroke(
        geom.wingLeftPath,
        geom.wingLeftSecondaryPath,
        wing1Style,
        wing1SecStyle,
        thickness * 0.9
      )}
      {renderStroke(
        geom.wingRightPath,
        geom.wingRightSecondaryPath,
        wing2Style,
        wing2SecStyle,
        thickness * 0.9
      )}
    </g>
  );
}

interface LabelProps extends Props {
  onPointerDown: (e: ReactPointerEvent<HTMLDivElement>) => void;
  registerEl: (el: HTMLElement | null) => void;
  isDragging?: boolean;
  /** Optional collision-free top-left rect computed by the layout engine. */
  labelRectOverride?: { x: number; y: number; w: number; h: number };
}

/**
 * Draggable floating fluorescent handwritten marker text near the arrow tail.
 * Dragging the text dynamically pulls the arrow shaft while keeping the arrow tip locked on target!
 */
export function ArrowLabel({
  annotation,
  viewport,
  order = 0,
  fromPxOverride,
  toPxOverride,
  isMoved = false,
  isDragging = false,
  labelRectOverride,
  surfaceTone = "dark",
  onPointerDown,
  registerEl,
}: LabelProps) {
  if (!annotation.label) return null;

  const from = fromPxOverride ?? toPixelPoint(annotation.from, viewport);
  const to = toPxOverride ?? toPixelPoint(annotation.to, viewport);
  const geom = sketchArrow(from, to, annotation.curve ?? 0.2, annotation.id);
  const palette = getPalette(annotation.color, surfaceTone);
  const backdropClass =
    surfaceTone === "light"
      ? "sw-letter-backdrop-light"
      : "sw-letter-backdrop";

  const writeDur = Math.min(340, Math.max(190, annotation.label.length * 12));
  const useRect = Boolean(labelRectOverride && !isMoved);
  const fallbackX = Math.max(
    130,
    Math.min(viewport.width - 130, geom.labelAnchor.x)
  );
  const fallbackY = Math.max(
    64,
    Math.min(viewport.height - 24, geom.labelAnchor.y)
  );
  const placedBox =
    useRect && labelRectOverride
      ? labelRectOverride
      : { x: fallbackX - 120, y: fallbackY - 40, w: 240, h: 40 };
  const nearViewportEdge =
    placedBox.x < 24 ||
    placedBox.y < 24 ||
    placedBox.x + placedBox.w > viewport.width - 24 ||
    placedBox.y + placedBox.h > viewport.height - 24;
  const tiltDeg = nearViewportEdge ? 0 : geom.labelTiltDeg;

  const labelStyle = (
    useRect && labelRectOverride
      ? {
          left: `${labelRectOverride.x}px`,
          top: `${labelRectOverride.y}px`,
          width: `${labelRectOverride.w}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform: tiltDeg === 0 ? undefined : `rotate(${tiltDeg.toFixed(1)}deg)`,
          "--sw-delay": `${order * 140 + 180}ms`,
          "--sw-write-dur": `${writeDur}ms`,
        }
      : {
          left: `${fallbackX}px`,
          top: `${fallbackY}px`,
          color: palette.ink,
          textShadow: palette.textShadow,
          transform:
            tiltDeg === 0
              ? "translate(-50%, -100%)"
              : `translate(-50%, -100%) rotate(${tiltDeg.toFixed(1)}deg)`,
          ...(isMoved
            ? {}
            : {
                "--sw-delay": `${order * 140 + 180}ms`,
                "--sw-write-dur": `${writeDur}ms`,
              }),
        }
  ) as CSSProperties;

  return (
    <div
      ref={registerEl}
      onPointerDown={onPointerDown}
      title="Drag to move label — arrow follows automatically"
      className={`${isMoved ? "" : "sw-handwrite"} sw-marker-display ${backdropClass} pointer-events-auto absolute max-w-[300px] overflow-visible px-1 py-0.5 text-center text-[29px] leading-[1.06] ${
        isDragging ? "cursor-grabbing" : "cursor-grab"
      }`}
      style={labelStyle}
    >
      {annotation.label}
    </div>
  );
}
