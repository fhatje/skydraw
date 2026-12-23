import { Check, Copy, GripHorizontal, X } from "lucide-react";
import {
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
  useState,
} from "react";

import type { PixelPoint, PixelRect } from "@/lib/coords";
import { nearestEdgePoint } from "@/lib/layout";
import { MathMarkdown } from "@/lib/mathMarkdown";
import { getPalette } from "@/lib/palette";
import { sketchArrow } from "@/lib/sketch";
import type { CalloutAnnotation, SurfaceTone } from "@/schema/annotations";

interface LeaderProps {
  annotation: CalloutAnnotation;
  cardRect: PixelRect;
  anchorPx: PixelPoint | null;
  order?: number;
  isMoved?: boolean;
  surfaceTone?: SurfaceTone;
}

/**
 * Hand-drawn glowing connector sweeping from the floating lightboard note to its screen anchor.
 * Re-anchors dynamically to the nearest perimeter edge as the note is dragged!
 */
export function CalloutLeaderLine({
  annotation,
  cardRect,
  anchorPx,
  order = 0,
  isMoved = false,
  surfaceTone = "dark",
}: LeaderProps) {
  if (!anchorPx) return null;
  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const edge = nearestEdgePoint(cardRect, anchorPx);
  const geom = sketchArrow(edge, anchorPx, 0.14, `leader-${annotation.id}`);

  const style = isMoved
    ? undefined
    : ({
        "--sw-path-len": `${geom.shaftLength}`,
        "--sw-dur": "420ms",
        "--sw-delay": `${order * 150 + 180}ms`,
      } as CSSProperties);

  return (
    <g>
      <path
        d={geom.shaftPath}
        fill="none"
        stroke={palette.contrastHalo}
        strokeWidth={isLight ? 5.5 : 7}
        strokeDasharray="10 8"
        strokeLinecap="round"
        opacity={isLight ? 0.85 : 0.38}
        style={{ filter: isLight ? "blur(1.2px)" : "blur(2.5px)" }}
      />
      <path
        d={geom.shaftPath}
        fill="none"
        stroke={palette.neon}
        strokeWidth={2.6}
        strokeDasharray="10 8"
        strokeLinecap="round"
        style={{ ...style, filter: palette.svgGlowFilter }}
      />
      <circle
        cx={anchorPx.x}
        cy={anchorPx.y}
        r={5}
        fill={isLight ? "#ffffff" : palette.core}
        stroke={palette.neon}
        strokeWidth={2.5}
        style={{ filter: palette.svgGlowFilter }}
      />
    </g>
  );
}

interface CardProps {
  annotation: CalloutAnnotation;
  cardRect: PixelRect;
  onDismiss: (id: string) => void;
  onPointerDown: (e: ReactPointerEvent<HTMLElement>) => void;
  registerEl: (el: HTMLElement | null) => void;
  order?: number;
  isMoved?: boolean;
  isDragging?: boolean;
  surfaceTone?: SurfaceTone;
}

/**
 * Draggable floating handwritten note + KaTeX derivation.
 * Adapts automatically between dark-mode neon lightboard and light-mode crisp paper-ink frosted glass.
 */
export function CalloutCard({
  annotation,
  cardRect,
  onDismiss,
  onPointerDown,
  registerEl,
  order = 0,
  isMoved = false,
  isDragging = false,
  surfaceTone = "dark",
}: CardProps) {
  const [copied, setCopied] = useState(false);
  const palette = getPalette(annotation.color, surfaceTone);
  const isLight = surfaceTone === "light";
  const backdropClass = isLight
    ? "sw-letter-backdrop-light"
    : "sw-letter-backdrop";

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(annotation.body_markdown);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Clipboard may be unavailable without focus
    }
  };

  const titleDelay = order * 140 + 140;
  const titleDur = Math.min(
    360,
    Math.max(200, (annotation.title?.length ?? 0) * 14)
  );
  const underlineDelay = titleDelay + Math.round(titleDur * 0.65);
  const bodyDelay = annotation.title ? underlineDelay + 110 : titleDelay;

  const containerStyle = {
    left: `${cardRect.x}px`,
    top: `${cardRect.y}px`,
    width: `${cardRect.w}px`,
    ...(isLight
      ? {
          backgroundColor: "rgba(255, 255, 255, 0.82)",
          backdropFilter: "blur(8px)",
          WebkitBackdropFilter: "blur(8px)",
          boxShadow:
            "0 10px 28px rgba(15, 23, 42, 0.10), 0 0 20px rgba(255, 255, 255, 0.72)",
        }
      : {}),
  } as CSSProperties;

  return (
    <article
      ref={registerEl}
      onPointerDown={onPointerDown}
      className={`group pointer-events-auto absolute overflow-visible ${
        isLight ? "rounded-2xl px-4 py-2.5" : "px-2 py-1"
      } ${isDragging ? "cursor-grabbing" : "cursor-grab"}`}
      style={containerStyle}
    >
      {/* Floating title + ghost hover controls (zero box/border around the ink) */}
      <div className="mb-1.5 flex items-start justify-between gap-2 overflow-visible">
        <div className="min-w-0 overflow-visible">
          {annotation.title && (
            <>
              <h3
                className={`${isMoved ? "" : "sw-handwrite"} sw-marker-display ${backdropClass} overflow-visible text-[34px] leading-[1.05]`}
                style={{
                  color: palette.core,
                  textShadow: palette.textShadow,
                  ...(isMoved
                    ? {}
                    : ({
                        "--sw-delay": `${titleDelay}ms`,
                        "--sw-write-dur": `${titleDur}ms`,
                      } as CSSProperties)),
                }}
              >
                {annotation.title}
              </h3>
              <svg
                width="100%"
                height="12"
                viewBox="0 0 240 12"
                preserveAspectRatio="none"
                className="mt-0.5 max-w-[260px] overflow-visible"
              >
                <path
                  d="M 2 7 Q 62 1, 122 6 T 236 4"
                  fill="none"
                  stroke={palette.neon}
                  strokeWidth="3.6"
                  strokeLinecap="round"
                  className={isMoved ? "" : "sw-draw"}
                  style={{
                    filter: palette.svgGlowFilter,
                    ...(isMoved
                      ? {}
                      : ({
                          "--sw-path-len": "250",
                          "--sw-dur": "240ms",
                          "--sw-delay": `${underlineDelay}ms`,
                        } as CSSProperties)),
                  }}
                />
                {!isLight && (
                  <path
                    d="M 2 7 Q 62 1, 122 6 T 236 4"
                    fill="none"
                    stroke={palette.core}
                    strokeWidth="1.3"
                    strokeLinecap="round"
                    opacity="0.95"
                    className={isMoved ? "" : "sw-draw"}
                    style={
                      isMoved
                        ? undefined
                        : ({
                            "--sw-path-len": "250",
                            "--sw-dur": "240ms",
                            "--sw-delay": `${underlineDelay}ms`,
                          } as CSSProperties)
                    }
                  />
                )}
              </svg>
            </>
          )}
        </div>

        {/* Minimal ghost controls appear softly only on hover; zero border around text */}
        <div
          onPointerDown={(e) => e.stopPropagation()}
          className="flex shrink-0 items-center gap-1 pt-1 opacity-0 transition-opacity group-hover:opacity-100"
        >
          <span
            title="Drag anywhere to move"
            className="flex h-7 w-7 items-center justify-center rounded-full bg-slate-950/65 text-slate-200/80"
          >
            <GripHorizontal className="h-3.5 w-3.5" />
          </span>
          <button
            type="button"
            onClick={handleCopy}
            title="Copy Markdown / LaTeX"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-slate-950/75 text-slate-200 transition hover:bg-white/20 hover:text-white"
          >
            {copied ? (
              <Check className="h-3.5 w-3.5 text-emerald-400" />
            ) : (
              <Copy className="h-3.5 w-3.5" />
            )}
          </button>
          <button
            type="button"
            onClick={() => onDismiss(annotation.id)}
            title="Dismiss note"
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-full bg-slate-950/75 text-slate-200 transition hover:bg-rose-500/35 hover:text-rose-200"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Pure floating radiant handwriting + glowing KaTeX formulas */}
      <div className="overflow-visible">
        <MathMarkdown
          content={annotation.body_markdown}
          palette={palette}
          surfaceTone={surfaceTone}
          baseDelayMs={bodyDelay}
          animate={!isMoved}
        />
      </div>
    </article>
  );
}
