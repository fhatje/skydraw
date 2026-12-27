import { type CSSProperties, type KeyboardEvent, useId } from "react";

import {
  clamp,
  toPixelPoint,
  type PixelRect,
  type ViewportSize,
} from "@/lib/coords";
import { getPalette } from "@/lib/palette";
import { sketchCircle } from "@/lib/sketch";
import type { StepBadgeAnnotation, SurfaceTone } from "@/schema/annotations";

export interface StepBadgeLayout {
  cx: number;
  cy: number;
  placeLeft: boolean;
  maxLabelW: number;
  labelRect: PixelRect | null;
}

/**
 * Computes the exact circle center, label side (`placeLeft`), width budget (`maxLabelW`),
 * and estimated bounding rectangle for a step badge label so layout collision avoidance
 * matches rendered geometry.
 */
export function computeStepBadgeLayout(
  annotation: StepBadgeAnnotation,
  viewport: ViewportSize
): StepBadgeLayout {
  const pos = toPixelPoint(annotation.at, viewport);
  const cx = clamp(pos.x, 30, Math.max(30, viewport.width - 30));
  const cy = clamp(pos.y, 30, Math.max(30, viewport.height - 30));
  const placeLeft = cx > viewport.width - 230;
  const maxLabelW = placeLeft
    ? Math.max(80, Math.min(240, Math.floor(cx - 30 - 12)))
    : Math.max(80, Math.min(240, Math.floor(viewport.width - (cx + 30) - 12)));

  if (!annotation.label) {
    return { cx, cy, placeLeft, maxLabelW, labelRect: null };
  }

  const estW = clamp(annotation.label.length * 13 + 16, 64, maxLabelW);
  const charsPerLine = Math.max(6, Math.floor(maxLabelW / 13));
  const estLines = Math.max(
    1,
    Math.ceil(annotation.label.length / charsPerLine)
  );
  const estH = estLines * 34 + 6;
  const x = placeLeft ? Math.max(12, cx - 30 - estW) : cx + 30;
  const y = clamp(cy - estH / 2, 8, Math.max(8, viewport.height - estH - 8));

  return {
    cx,
    cy,
    placeLeft,
    maxLabelW,
    labelRect: { x, y, w: estW, h: estH },
  };
}

interface Props {
  annotation: StepBadgeAnnotation;
  viewport: ViewportSize;
  order?: number;
  surfaceTone?: SurfaceTone;
  enableDirectClickFallback?: boolean;
  onClickDismiss?: () => void;
  registerEl?: (el: HTMLElement | null) => void;
}

/**
 * Hand-circled step numeral floating directly on the glassboard or paper surface.
 * Circle and label are clean siblings inside a non-transformed, unconstrained wrapper
 * so WebKitGTK can never clip or corrupt label text at animation completion.
 */
export function StepBadgeOverlay({
  annotation,
  viewport,
  order = 0,
  surfaceTone = "dark",
  enableDirectClickFallback = false,
  onClickDismiss,
  registerEl,
}: Props) {
  const rawId = useId();
  const filterId = `sw-badge-neon-${rawId.replace(/[^a-zA-Z0-9_-]/g, "")}`;

  const { cx, cy, placeLeft, maxLabelW } = computeStepBadgeLayout(
    annotation,
    viewport
  );

  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const backdropClass = isLight
    ? "sw-letter-backdrop-light"
    : "sw-letter-backdrop";

  // Smooth C¹ 2-pass Excalidraw circle centered cleanly inside the 44x44 badge
  const loop = sketchCircle({ x: 2, y: 2, w: 40, h: 40 }, annotation.id, {
    padX: 0,
    padY: 0,
  });

  const isDirectClickable = Boolean(
    enableDirectClickFallback && annotation.dismiss_on_click
  );
  const strokeWidth = 3.4;

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!isDirectClickable || !onClickDismiss) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      onClickDismiss();
    }
  };

  return (
    <div
      className="pointer-events-none absolute overflow-visible"
      style={{
        left: `${cx - 22}px`,
        top: `${cy - 22}px`,
      }}
    >
      {/* Only the 44x44 badge circle carries sw-write pop-in & optional direct-click fallback hit target */}
      <div
        ref={isDirectClickable ? registerEl : undefined}
        onClick={
          isDirectClickable && onClickDismiss
            ? (e) => {
                e.stopPropagation();
                onClickDismiss();
              }
            : undefined
        }
        onKeyDown={isDirectClickable ? handleKeyDown : undefined}
        role={isDirectClickable ? "button" : undefined}
        tabIndex={isDirectClickable ? 0 : undefined}
        title={isDirectClickable ? "Click to dismiss" : undefined}
        className={`sw-write relative flex h-11 w-11 items-center justify-center overflow-visible ${
          isDirectClickable
            ? "pointer-events-auto cursor-pointer transition-transform duration-150 hover:scale-105"
            : "pointer-events-none"
        }`}
        style={
          {
            "--sw-delay": `${order * 150 + 80}ms`,
          } as CSSProperties
        }
      >
        <svg
          width={44}
          height={44}
          viewBox="0 0 44 44"
          className="pointer-events-none absolute inset-0 overflow-visible"
        >
          {!isLight && (
            <defs>
              <filter
                id={filterId}
                x="-80%"
                y="-80%"
                width="260%"
                height="260%"
                colorInterpolationFilters="sRGB"
              >
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="1.6"
                  result="blur1"
                />
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="4.5"
                  result="blur2"
                />
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="9.5"
                  result="blur3"
                />
                <feMerge>
                  <feMergeNode in="blur3" />
                  <feMergeNode in="blur2" />
                  <feMergeNode in="blur1" />
                  <feMergeNode in="SourceGraphic" />
                </feMerge>
              </filter>
            </defs>
          )}

          {isLight ? (
            <>
              <circle
                cx={22}
                cy={22}
                r={19}
                fill="rgba(255, 255, 255, 0.9)"
              />
              <path
                d={loop.primaryPath}
                fill="none"
                stroke={palette.contrastHalo}
                strokeWidth={strokeWidth + 4.2}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={0.9}
                style={{ filter: "blur(1.2px)" }}
              />
              <path
                d={loop.primaryPath}
                fill="none"
                stroke={palette.neon}
                strokeWidth={strokeWidth}
                strokeLinecap="round"
                strokeLinejoin="round"
              />
              <path
                d={loop.secondaryPath}
                fill="none"
                stroke={palette.neon}
                strokeWidth={strokeWidth * 0.52}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={0.58}
              />
            </>
          ) : (
            <>
              {/* 1) Optical multi-pass neon primary stroke */}
              <path
                d={loop.primaryPath}
                fill="none"
                stroke={palette.neon}
                strokeWidth={strokeWidth}
                strokeLinecap="round"
                strokeLinejoin="round"
                filter={`url(#${filterId})`}
              />
              {/* 2) Delicate Excalidraw 2nd hand-drawn pass */}
              <path
                d={loop.secondaryPath}
                fill="none"
                stroke={palette.neon}
                strokeWidth={strokeWidth * 0.52}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={0.64}
              />
              {/* 3) Crisp hot white neon-tube filament core */}
              <path
                d={loop.primaryPath}
                fill="none"
                stroke={palette.core}
                strokeWidth={Math.max(1.1, strokeWidth * 0.28)}
                strokeLinecap="round"
                strokeLinejoin="round"
                opacity={0.92}
              />
            </>
          )}
        </svg>
        <span
          className={`sw-marker-display ${backdropClass} pointer-events-none relative text-[27px] leading-none`}
          style={{
            color: palette.core,
            textShadow: palette.textShadow,
          }}
        >
          {annotation.step}
        </span>
      </div>

      {/* Sibling label container handles vertical centering so sw-handwrite's translate animation never collides with -translate-y-1/2 */}
      {annotation.label && (
        <div
          className={`pointer-events-none absolute top-1/2 -translate-y-1/2 overflow-visible ${
            placeLeft ? "right-[52px] text-right" : "left-[52px] text-left"
          }`}
          style={{ maxWidth: `${maxLabelW}px` }}
        >
          <span
            className={`sw-handwrite sw-marker-display ${backdropClass} block w-max max-w-full overflow-visible text-[27px] leading-tight break-words`}
            style={
              {
                color: palette.ink,
                textShadow: palette.textShadow,
                "--sw-delay": `${order * 140 + 180}ms`,
                "--sw-write-dur": "260ms",
              } as CSSProperties
            }
          >
            {annotation.label}
          </span>
        </div>
      )}
    </div>
  );
}
