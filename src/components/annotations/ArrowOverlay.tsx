import type { CSSProperties, PointerEvent as ReactPointerEvent } from "react";

import {
  toPixelPoint,
  type PixelPoint,
  type ViewportSize,
} from "@/lib/coords";
import { promptBarSafeRect } from "@/lib/layout";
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
 * Renders a fluorescent glassboard marker arrow (dark surfaces) or saturated paper-ink
 * marker arrow (light surfaces) with sequential hand-drawn open-V arrowhead strokes.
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
  const thickness = annotation.thickness ?? 6.2;

  const geom = sketchArrow(from, to, annotation.curve ?? 0.2, annotation.id);
  const baseDelay = order * 150;
  const shaftDur = 440;
  const wingDelay = baseDelay + shaftDur - 70;

  const drawClass = isMoved ? "" : "sw-draw";

  const shaftStyle = isMoved
    ? undefined
    : ({
        "--sw-path-len": `${geom.shaftLength}`,
        "--sw-dur": `${shaftDur}ms`,
        "--sw-delay": `${baseDelay}ms`,
      } as CSSProperties);

  const wing1Style = isMoved
    ? undefined
    : ({
        "--sw-path-len": `${geom.wingLength}`,
        "--sw-dur": "180ms",
        "--sw-delay": `${wingDelay}ms`,
      } as CSSProperties);

  const wing2Style = isMoved
    ? undefined
    : ({
        "--sw-path-len": `${geom.wingLength}`,
        "--sw-dur": "180ms",
        "--sw-delay": `${wingDelay + 70}ms`,
      } as CSSProperties);

  const renderFluorescentPath = (
    d: string,
    style: CSSProperties | undefined,
    width: number
  ) => (
    <>
      <path
        d={d}
        fill="none"
        stroke={palette.contrastHalo}
        strokeWidth={width + (isLight ? 5 : 8)}
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity={isLight ? 0.88 : 0.42}
        className={drawClass}
        style={{ ...style, filter: isLight ? "blur(1.5px)" : "blur(3px)" }}
      />
      <path
        d={d}
        fill="none"
        stroke={palette.glowSoft}
        strokeWidth={width + (isLight ? 4 : 10)}
        strokeLinecap="round"
        strokeLinejoin="round"
        className={drawClass}
        style={style}
      />
      <path
        d={d}
        fill="none"
        stroke={palette.neon}
        strokeWidth={width}
        strokeLinecap="round"
        strokeLinejoin="round"
        className={drawClass}
        style={{ ...style, filter: palette.svgGlowFilter }}
      />
      <path
        d={d}
        fill="none"
        stroke={palette.core}
        strokeWidth={Math.max(1.5, width * 0.28)}
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity={isLight ? 0.36 : 0.82}
        className={drawClass}
        style={style}
      />
    </>
  );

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
          style={{ filter: palette.svgGlowFilter }}
        />
      )}

      {renderFluorescentPath(geom.shaftPath, shaftStyle, thickness)}
      {renderFluorescentPath(geom.wingLeftPath, wing1Style, thickness * 0.92)}
      {renderFluorescentPath(geom.wingRightPath, wing2Style, thickness * 0.92)}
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

  const writeDur = Math.min(360, Math.max(190, annotation.label.length * 13));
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
  const promptSafe = promptBarSafeRect(viewport);
  const overlapsPromptX =
    placedBox.x < promptSafe.x + promptSafe.w + 24 &&
    placedBox.x + placedBox.w > promptSafe.x - 24;
  const nearPromptBar =
    overlapsPromptX && placedBox.y < promptSafe.y + promptSafe.h + 24;
  const nearViewportEdge =
    placedBox.x < 24 ||
    placedBox.y < 24 ||
    placedBox.x + placedBox.w > viewport.width - 24 ||
    placedBox.y + placedBox.h > viewport.height - 24;
  const tiltDeg = nearPromptBar || nearViewportEdge ? 0 : geom.labelTiltDeg;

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
