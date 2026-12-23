import type { CSSProperties } from "react";

import { clamp, toPixelPoint, type ViewportSize } from "@/lib/coords";
import { getPalette } from "@/lib/palette";
import { sketchCircle } from "@/lib/sketch";
import type { StepBadgeAnnotation, SurfaceTone } from "@/schema/annotations";

interface Props {
  annotation: StepBadgeAnnotation;
  viewport: ViewportSize;
  order?: number;
  surfaceTone?: SurfaceTone;
}

/**
 * Hand-circled step numeral floating directly on the glassboard or paper surface.
 */
export function StepBadgeOverlay({
  annotation,
  viewport,
  order = 0,
  surfaceTone = "dark",
}: Props) {
  const pos = toPixelPoint(annotation.at, viewport);
  const cx = clamp(pos.x, 30, Math.max(30, viewport.width - 30));
  const cy = clamp(pos.y, 30, Math.max(30, viewport.height - 30));
  const placeLeft = cx > viewport.width - 230;
  const maxLabelW = placeLeft
    ? Math.max(80, Math.min(240, Math.floor(cx - 30 - 12)))
    : Math.max(80, Math.min(240, Math.floor(viewport.width - (cx + 30) - 12)));

  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const backdropClass = isLight
    ? "sw-letter-backdrop-light"
    : "sw-letter-backdrop";
  const loop = sketchCircle({ x: 8, y: 8, w: 28, h: 28 }, annotation.id);

  const wrapStyle = {
    left: `${cx - 22}px`,
    top: `${cy - 22}px`,
    "--sw-delay": `${order * 150 + 80}ms`,
  } as CSSProperties;

  return (
    <div
      className="sw-write pointer-events-none absolute h-11 w-11"
      style={wrapStyle}
    >
      <div className="relative flex h-11 w-11 items-center justify-center">
        <svg
          width={44}
          height={44}
          viewBox="0 0 44 44"
          className="absolute inset-0 overflow-visible"
        >
          {isLight && (
            <circle
              cx={22}
              cy={22}
              r={18}
              fill="rgba(255, 255, 255, 0.9)"
            />
          )}
          <path
            d={loop.path}
            fill="none"
            stroke={palette.contrastHalo}
            strokeWidth={isLight ? 5 : 7}
            strokeLinecap="round"
            opacity={isLight ? 0.88 : 0.4}
            style={{ filter: isLight ? "blur(1.2px)" : "blur(2.5px)" }}
          />
          <path
            d={loop.path}
            fill="none"
            stroke={palette.neon}
            strokeWidth={3.6}
            strokeLinecap="round"
            style={{ filter: palette.svgGlowFilter }}
          />
          {!isLight && (
            <path
              d={loop.path}
              fill="none"
              stroke={palette.core}
              strokeWidth={1.1}
              strokeLinecap="round"
              opacity={0.85}
            />
          )}
        </svg>
        <span
          className={`sw-marker-display ${backdropClass} relative text-[27px] leading-none`}
          style={{
            color: palette.core,
            textShadow: palette.textShadow,
          }}
        >
          {annotation.step}
        </span>
      </div>

      {annotation.label && (
        <span
          className={`sw-handwrite sw-marker-display ${backdropClass} absolute top-1/2 w-max -translate-y-1/2 overflow-visible text-[27px] leading-tight break-words ${
            placeLeft ? "right-[52px] text-right" : "left-[52px] text-left"
          }`}
          style={{
            maxWidth: `${maxLabelW}px`,
            color: palette.ink,
            textShadow: palette.textShadow,
            "--sw-delay": `${order * 140 + 180}ms`,
            "--sw-write-dur": "280ms",
          } as CSSProperties}
        >
          {annotation.label}
        </span>
      )}
    </div>
  );
}
