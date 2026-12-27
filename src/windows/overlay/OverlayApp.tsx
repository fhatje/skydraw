import "@fontsource/caveat/500.css";
import "@fontsource/caveat/600.css";
import "@fontsource/caveat/700.css";
import "katex/dist/katex.min.css";
import "@/styles/global.css";

import {
  type PointerEvent as ReactPointerEvent,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";

import {
  ArrowLabel,
  ArrowOverlay,
} from "@/components/annotations/ArrowOverlay";
import {
  CalloutCard,
  CalloutLeaderLine,
} from "@/components/annotations/CalloutCard";
import {
  HighlightLabel,
  HighlightOverlay,
} from "@/components/annotations/HighlightOverlay";
import {
  computeStepBadgeLayout,
  StepBadgeOverlay,
} from "@/components/annotations/StepBadgeOverlay";
import {
  clamp,
  toPixelPoint,
  toPixelRect,
  type PixelPoint,
  type PixelRect,
} from "@/lib/coords";
import {
  api,
  type HitRect,
  onOverlayCaptureMask,
  onOverlayUpdate,
  onStatusUpdate,
} from "@/lib/ipc";
import {
  inflateRect,
  nearestEdgePoint,
  pointObstacle,
  resolveCalloutRect,
  resolveFloatingLabelRect,
  snapArrowTipToHighlightEdge,
} from "@/lib/layout";
import { ANNOTATION_COLORS, PALETTES_DARK } from "@/lib/palette";
import { sketchArrow } from "@/lib/sketch";
import type {
  ArrowAnnotation,
  CalloutAnnotation,
  HighlightAnnotation,
  OverlaySnapshot,
  StepBadgeAnnotation,
} from "@/schema/annotations";

const EMPTY_SNAPSHOT: OverlaySnapshot = {
  annotations: [],
  summary: null,
  interactive: false,
  revision: 0,
  surface_tone: "dark",
};

interface DragOffset {
  dx: number;
  dy: number;
}

interface ActiveDrag {
  id: string;
  pointerId: number;
  target: HTMLElement | null;
  startClientX: number;
  startClientY: number;
  originDx: number;
  originDy: number;
}

interface AnnotationKeyEntry {
  sig: string;
  epoch: number;
}

/** Distance from a point to a rectangle (0 if inside). */
function distanceToRect(pt: PixelPoint, r: PixelRect): number {
  const dx = Math.max(r.x - pt.x, 0, pt.x - (r.x + r.w));
  const dy = Math.max(r.y - pt.y, 0, pt.y - (r.y + r.h));
  return Math.hypot(dx, dy);
}

export function OverlayApp() {
  const [snapshot, setSnapshot] = useState<OverlaySnapshot>(EMPTY_SNAPSHOT);
  const [viewport, setViewport] = useState(() => ({
    width: window.innerWidth,
    height: window.innerHeight,
  }));
  const [dragOffsets, setDragOffsets] = useState<Record<string, DragOffset>>(
    {}
  );
  const [measuredHeights, setMeasuredHeights] = useState<
    Record<string, number>
  >({});
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [captureMasked, setCaptureMasked] = useState(false);
  const [globalClickDismissSupported, setGlobalClickDismissSupported] =
    useState(true);
  const [annotationKeys, setAnnotationKeys] = useState<
    Record<string, AnnotationKeyEntry>
  >({});
  const keyCounterRef = useRef(0);
  const prevSigsRef = useRef<Map<string, string>>(new Map());
  const activeDragRef = useRef<ActiveDrag | null>(null);
  const hitElementsRef = useRef<Map<string, HTMLElement>>(new Map());

  const applySnapshot = useCallback((next: OverlaySnapshot) => {
    const validIds = new Set<string>();
    const unchangedIds = new Set<string>();
    const nextSigs = new Map<string, string>();
    const prevSigs = prevSigsRef.current;

    for (const ann of next.annotations) {
      validIds.add(ann.id);
      const sig = JSON.stringify(ann);
      nextSigs.set(ann.id, sig);
      if (prevSigs.get(ann.id) === sig) {
        unchangedIds.add(ann.id);
      }
    }
    prevSigsRef.current = nextSigs;

    setSnapshot(next);
    setAnnotationKeys((prev) => {
      const updated: Record<string, AnnotationKeyEntry> = {};
      for (const ann of next.annotations) {
        const sig = nextSigs.get(ann.id) ?? "";
        const existing = prev[ann.id];
        if (existing && existing.sig === sig) {
          updated[ann.id] = existing;
        } else {
          keyCounterRef.current += 1;
          updated[ann.id] = { sig, epoch: keyCounterRef.current };
        }
      }
      return updated;
    });
    // Prune drag offsets & cached heights only for removed (or modified) annotations
    setDragOffsets((prev) => {
      const cleaned: Record<string, DragOffset> = {};
      for (const [id, offset] of Object.entries(prev)) {
        if (validIds.has(id)) cleaned[id] = offset;
      }
      return cleaned;
    });
    setMeasuredHeights((prev) => {
      const cleaned: Record<string, number> = {};
      for (const [id, height] of Object.entries(prev)) {
        if (unchangedIds.has(id)) cleaned[id] = height;
      }
      return cleaned;
    });
  }, []);

  useEffect(() => {
    const onResize = () =>
      setViewport({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    let active = true;
    api
      .getOverlaySnapshot()
      .then((initial) => {
        if (active) applySnapshot(initial);
      })
      .catch(() => {});

    api
      .getRuntimeState()
      .then((state) => {
        if (active) {
          setGlobalClickDismissSupported(
            state.platform.global_click_dismiss_supported
          );
        }
      })
      .catch(() => {});

    const unlistenPromise = onOverlayUpdate((next) => {
      if (!active) return;
      applySnapshot(next);
    });

    const unlistenStatusPromise = onStatusUpdate((state) => {
      if (active) {
        setGlobalClickDismissSupported(
          state.platform.global_click_dismiss_supported
        );
      }
    });

    const unlistenMaskPromise = onOverlayCaptureMask((masked) => {
      if (active) setCaptureMasked(masked);
    });

    return () => {
      active = false;
      unlistenPromise.then((fn) => fn()).catch(() => {});
      unlistenStatusPromise.then((fn) => fn()).catch(() => {});
      unlistenMaskPromise.then((fn) => fn()).catch(() => {});
    };
  }, [applySnapshot]);

  const syncHitRegions = useCallback(() => {
    const regions: HitRect[] = [];
    for (const el of hitElementsRef.current.values()) {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        regions.push({ x: r.left, y: r.top, w: r.width, h: r.height });
      }
    }
    api.setOverlayHitRegions(regions).catch(() => {});
  }, []);

  // Re-sync hover hit-regions whenever annotations, viewport, or dragged positions change
  useEffect(() => {
    const raf = window.requestAnimationFrame(syncHitRegions);
    const settle = window.setTimeout(syncHitRegions, 420);
    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(settle);
    };
  }, [
    snapshot.annotations,
    snapshot.revision,
    viewport,
    dragOffsets,
    measuredHeights,
    globalClickDismissSupported,
    syncHitRegions,
  ]);

  // Global pointer tracking for smooth 60fps dragging
  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const drag = activeDragRef.current;
      if (!drag) return;
      const dx = drag.originDx + (e.clientX - drag.startClientX);
      const dy = drag.originDy + (e.clientY - drag.startClientY);
      setDragOffsets((prev) => ({
        ...prev,
        [drag.id]: { dx, dy },
      }));
    };

    const endDrag = () => {
      const drag = activeDragRef.current;
      if (!drag) return;
      if (drag.target) {
        try {
          if (drag.target.hasPointerCapture(drag.pointerId)) {
            drag.target.releasePointerCapture(drag.pointerId);
          }
        } catch {
          // Element may have unmounted or capture already released
        }
      }
      activeDragRef.current = null;
      setDraggingId(null);
      api.setOverlayDragging(false).catch(() => {});
      window.requestAnimationFrame(syncHitRegions);
    };

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
    window.addEventListener("blur", endDrag);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", endDrag);
      window.removeEventListener("pointercancel", endDrag);
      window.removeEventListener("blur", endDrag);
      if (activeDragRef.current) {
        activeDragRef.current = null;
        api.setOverlayDragging(false).catch(() => {});
      }
    };
  }, [syncHitRegions]);

  const startDrag = useCallback(
    (id: string, e: ReactPointerEvent<HTMLElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // Ignore if pointer capture is unsupported for synthetic events
      }
      const existing = dragOffsets[id] ?? { dx: 0, dy: 0 };
      activeDragRef.current = {
        id,
        pointerId: e.pointerId,
        target: e.currentTarget,
        startClientX: e.clientX,
        startClientY: e.clientY,
        originDx: existing.dx,
        originDy: existing.dy,
      };
      setDraggingId(id);
      api.setOverlayDragging(true).catch(() => {});
    },
    [dragOffsets]
  );

  const registerHitElement = useCallback(
    (key: string) => (el: HTMLElement | null) => {
      if (el) {
        hitElementsRef.current.set(key, el);
      } else {
        hitElementsRef.current.delete(key);
      }
    },
    []
  );

  const arrows = useMemo(
    () =>
      snapshot.annotations.filter(
        (a): a is ArrowAnnotation => a.kind === "arrow"
      ),
    [snapshot.annotations]
  );

  const highlights = useMemo(
    () =>
      snapshot.annotations.filter(
        (a): a is HighlightAnnotation => a.kind === "highlight"
      ),
    [snapshot.annotations]
  );

  const badges = useMemo(
    () =>
      snapshot.annotations.filter(
        (a): a is StepBadgeAnnotation => a.kind === "step_badge"
      ),
    [snapshot.annotations]
  );

  const surfaceTone = snapshot.surface_tone ?? "dark";

  const highlightPixelRects = useMemo(
    () => highlights.map((h) => toPixelRect(h.rect, viewport)),
    [highlights, viewport]
  );

  // Measure real rendered callout heights so tall notes never overflow bottom/right edges
  useLayoutEffect(() => {
    const next: Record<string, number> = {};
    let changed = false;
    for (const [key, el] of hitElementsRef.current.entries()) {
      if (!key.startsWith("callout-")) continue;
      const id = key.slice("callout-".length);
      const h = Math.ceil(el.offsetHeight);
      if (h > 20) {
        next[id] = h;
        const prev = measuredHeights[id];
        if (prev === undefined || Math.abs(prev - h) > 6) {
          changed = true;
        }
      }
    }
    if (changed) {
      setMeasuredHeights((prev) => ({ ...prev, ...next }));
    }
  }, [snapshot.annotations, snapshot.revision, viewport, measuredHeights]);

  // Protected no-fly zones around EVERY marked target so generated text/notes never cover them
  const targetObstacles = useMemo(() => {
    const obs: PixelRect[] = [];
    for (const h of highlights) {
      obs.push(inflateRect(toPixelRect(h.rect, viewport), 22));
    }
    for (const a of arrows) {
      obs.push(pointObstacle(toPixelPoint(a.to, viewport), 65, 50));
    }
    for (const b of badges) {
      obs.push(pointObstacle(toPixelPoint(b.at, viewport), 38, 38));
    }
    for (const ann of snapshot.annotations) {
      if (ann.kind === "callout" && ann.anchor) {
        obs.push(pointObstacle(toPixelPoint(ann.anchor, viewport), 52, 44));
      }
    }
    return obs;
  }, [highlights, arrows, badges, snapshot.annotations, viewport]);

  // Estimated rectangles for step badge labels so callouts & floating labels never overlap them
  const stepBadgeLabelObstacles = useMemo(() => {
    const rects: PixelRect[] = [];
    for (const b of badges) {
      const { labelRect } = computeStepBadgeLayout(b, viewport);
      if (labelRect) {
        rects.push(inflateRect(labelRect, 10));
      }
    }
    return rects;
  }, [badges, viewport]);

  // Base (pre-drag) callout placements with smart screen-wide distribution & real measured heights
  const baseCalloutPlacements = useMemo(() => {
    const callouts = snapshot.annotations.filter(
      (a): a is CalloutAnnotation => a.kind === "callout"
    );
    const placed: Array<{
      annotation: CalloutAnnotation;
      baseRect: PixelRect;
      anchorPx: PixelPoint | null;
    }> = [];

    const maxCardW = Math.min(500, Math.max(280, Math.round(viewport.width * 0.36)));

    for (const c of callouts) {
      const width = clamp(c.width_px ?? 410, 260, maxCardW);
      const blockMaths = (c.body_markdown.match(/\$\$/g)?.length ?? 0) / 2;
      const proseLen = c.body_markdown.replace(/\$\$[\s\S]*?\$\$/g, "").length;
      const fallbackHeight = Math.min(
        Math.max(220, viewport.height - 140),
        Math.max(
          150,
          (c.title ? 66 : 16) +
            Math.ceil(proseLen / 38) * 34 +
            blockMaths * 78 +
            24
        )
      );
      const estimatedHeight = Math.min(
        Math.max(160, viewport.height - 64),
        measuredHeights[c.id] ?? fallbackHeight
      );
      const preferred = toPixelPoint(c.preferred_pos, viewport);
      const anchorPx = c.anchor ? toPixelPoint(c.anchor, viewport) : null;
      const baseRect = resolveCalloutRect({
        preferred,
        width,
        estimatedHeight,
        viewport,
        obstacles: targetObstacles,
        softObstacles: [
          ...stepBadgeLabelObstacles,
          ...placed.map((p) => inflateRect(p.baseRect, 18)),
        ],
        anchor: anchorPx,
        margin: 24,
      });
      placed.push({ annotation: c, baseRect, anchorPx });
    }
    return placed;
  }, [
    snapshot.annotations,
    targetObstacles,
    stepBadgeLabelObstacles,
    measuredHeights,
    viewport,
  ]);

  // Apply live drag offsets to callouts (clamped strictly inside screen bounds)
  const calloutPlacements = useMemo(
    () =>
      baseCalloutPlacements.map((item) => {
        const offset = dragOffsets[item.annotation.id];
        const isMoved = Boolean(
          offset && (Math.abs(offset.dx) > 0.5 || Math.abs(offset.dy) > 0.5)
        );
        const rect: PixelRect = offset
          ? {
              ...item.baseRect,
              x: clamp(
                item.baseRect.x + offset.dx,
                16,
                Math.max(16, viewport.width - item.baseRect.w - 16)
              ),
              y: clamp(
                item.baseRect.y + offset.dy,
                16,
                Math.max(16, viewport.height - item.baseRect.h - 16)
              ),
            }
          : item.baseRect;
        return { ...item, rect, isMoved };
      }),
    [baseCalloutPlacements, dragOffsets, viewport]
  );

  // Dynamically resolve each arrow's tail `from` and edge-snapped `to` position:
  // 1) If the user dragged this arrow's own label -> move its tail directly
  // 2) Else if the arrow's original tail sat near a callout that was dragged -> smoothly follow the callout's nearest edge!
  // 3) Always snap tips landing inside/near a Highlight box onto its outer edge so numbers/button text stay 100% readable.
  const resolvedArrows = useMemo(
    () =>
      arrows.map((arrow) => {
        const baseFrom = toPixelPoint(arrow.from, viewport);
        const rawToPx = toPixelPoint(arrow.to, viewport);
        const ownOffset = dragOffsets[arrow.id];

        let fromPx = baseFrom;
        let isMoved = false;

        if (
          ownOffset &&
          (Math.abs(ownOffset.dx) > 0.5 || Math.abs(ownOffset.dy) > 0.5)
        ) {
          fromPx = {
            x: clamp(baseFrom.x + ownOffset.dx, 24, viewport.width - 24),
            y: clamp(baseFrom.y + ownOffset.dy, 36, viewport.height - 24),
          };
          isMoved = true;
        } else {
          // Check if arrow originates near a moved callout note
          for (const c of calloutPlacements) {
            if (c.isMoved && distanceToRect(baseFrom, c.baseRect) <= 95) {
              fromPx = nearestEdgePoint(c.rect, rawToPx);
              isMoved = true;
              break;
            }
          }
        }

        const toPx = snapArrowTipToHighlightEdge(
          fromPx,
          rawToPx,
          highlightPixelRects
        );

        return {
          annotation: arrow,
          fromPx,
          toPx,
          isMoved,
        };
      }),
    [arrows, calloutPlacements, dragOffsets, highlightPixelRects, viewport]
  );

  // Collision-free placement for highlight & arrow labels so no label clips or covers targets/notes
  const { highlightLabelRects, arrowLabelRects } = useMemo(() => {
    const soft: PixelRect[] = [
      ...calloutPlacements.map((c) => inflateRect(c.rect, 14)),
      ...stepBadgeLabelObstacles,
    ];
    const hlRects: Record<string, PixelRect> = {};
    const alRects: Record<string, PixelRect> = {};

    for (const h of highlights) {
      if (!h.label) continue;
      const r = toPixelRect(h.rect, viewport);
      const estW = clamp(h.label.length * 13 + 24, 110, 280);
      const estLines = Math.max(1, Math.ceil(h.label.length / 20));
      const estH = estLines * 34 + 6;
      const placed = resolveFloatingLabelRect({
        preferredCenter: { x: r.x + estW / 2, y: r.y - estH / 2 - 6 },
        width: estW,
        height: estH,
        viewport,
        targetObstacles,
        softObstacles: soft,
      });
      hlRects[h.id] = placed;
      soft.push(inflateRect(placed, 8));
    }

    for (const item of resolvedArrows) {
      const label = item.annotation.label;
      if (!label) continue;
      const geom = sketchArrow(
        item.fromPx,
        item.toPx,
        item.annotation.curve ?? 0.2,
        item.annotation.id
      );
      const estW = clamp(label.length * 13 + 24, 130, 300);
      const estLines = Math.max(1, Math.ceil(label.length / 22));
      const estH = estLines * 34 + 10;
      const placed = resolveFloatingLabelRect({
        preferredCenter: {
          x: geom.labelAnchor.x,
          y: geom.labelAnchor.y - estH / 2,
        },
        width: estW,
        height: estH,
        viewport,
        targetObstacles,
        softObstacles: soft,
      });
      alRects[item.annotation.id] = placed;
      soft.push(inflateRect(placed, 8));
    }

    return { highlightLabelRects: hlRects, arrowLabelRects: alRects };
  }, [
    highlights,
    resolvedArrows,
    calloutPlacements,
    stepBadgeLabelObstacles,
    targetObstacles,
    viewport,
  ]);

  const handleDismiss = (id: string) => {
    api.dismissAnnotation(id).catch((err) => {
      console.error("overmark: dismissAnnotation failed:", err);
    });
  };

  const handleDismissClickTarget = useCallback((id: string) => {
    api.dismissClickTarget(id).catch(() => {});
  }, []);

  const handleExitInteractive = () => {
    api.setOverlayInteractive(false).catch(() => {});
  };

  const keyFor = (prefix: string, id: string) =>
    `${prefix}-${id}-${annotationKeys[id]?.epoch ?? 0}`;

  return (
    <div
      className="relative h-screen w-screen overflow-hidden bg-transparent select-none"
      style={{
        visibility: captureMasked ? "hidden" : "visible",
        opacity: captureMasked ? 0 : 1,
      }}
    >
      {snapshot.interactive && (
        <div className="pointer-events-auto fixed bottom-5 left-1/2 z-50 flex -translate-x-1/2 items-center gap-3 rounded-full border border-cyan-400/50 bg-slate-950/90 px-4 py-1.5 text-xs font-medium text-cyan-200 shadow-2xl backdrop-blur-md">
          <span>Interactive lock active — drag, copy, or dismiss notes</span>
          <button
            type="button"
            onClick={handleExitInteractive}
            className="rounded-full bg-cyan-300 px-2.5 py-0.5 font-semibold text-slate-950 transition hover:bg-cyan-200"
          >
            Back to Smart Click-Through
          </button>
        </div>
      )}

      {/* Fullscreen SVG layer: glowing fluorescent highlights, dynamic leader lines, dynamic arrows */}
      <svg
        width={viewport.width}
        height={viewport.height}
        viewBox={`0 0 ${viewport.width} ${viewport.height}`}
        className="pointer-events-none absolute inset-0"
      >
        <defs>
          {ANNOTATION_COLORS.map((color) => {
            const p = PALETTES_DARK[color];
            return (
              <filter
                key={p.svgFilterId}
                id={p.svgFilterId}
                x="-50%"
                y="-50%"
                width="200%"
                height="200%"
                colorInterpolationFilters="sRGB"
              >
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="1.8"
                  result="blur1"
                />
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="5"
                  result="blur2"
                />
                <feGaussianBlur
                  in="SourceGraphic"
                  stdDeviation="11"
                  result="blur3"
                />
                <feMerge>
                  <feMergeNode in="blur3" />
                  <feMergeNode in="blur2" />
                  <feMergeNode in="blur1" />
                  <feMergeNode in="SourceGraphic" />
                </feMerge>
              </filter>
            );
          })}
        </defs>
        {highlights.map((h, i) => (
          <HighlightOverlay
            key={keyFor("hl-svg", h.id)}
            annotation={h}
            viewport={viewport}
            order={i}
            surfaceTone={surfaceTone}
          />
        ))}
        {calloutPlacements.map(({ annotation, rect, anchorPx, isMoved }, i) => {
          const snappedAnchorPx = anchorPx
            ? snapArrowTipToHighlightEdge(
                nearestEdgePoint(rect, anchorPx),
                anchorPx,
                highlightPixelRects
              )
            : null;
          return (
            <CalloutLeaderLine
              key={keyFor("leader", annotation.id)}
              annotation={annotation}
              cardRect={rect}
              anchorPx={snappedAnchorPx}
              order={highlights.length + arrows.length + i}
              isMoved={isMoved}
              surfaceTone={surfaceTone}
            />
          );
        })}
        {resolvedArrows.map(({ annotation, fromPx, toPx, isMoved }, i) => (
          <ArrowOverlay
            key={keyFor("arrow-svg", annotation.id)}
            annotation={annotation}
            viewport={viewport}
            order={highlights.length + i}
            fromPxOverride={fromPx}
            toPxOverride={toPx}
            isMoved={isMoved}
            surfaceTone={surfaceTone}
          />
        ))}
      </svg>

      {/* HTML layer: CalloutCards sit at z-10 underneath floating labels & step badges at z-20 */}
      <div className="pointer-events-none absolute inset-0 z-10">
        {calloutPlacements.map(({ annotation, rect, isMoved }, i) => (
          <CalloutCard
            key={keyFor("callout", annotation.id)}
            annotation={annotation}
            cardRect={rect}
            onDismiss={handleDismiss}
            onPointerDown={(e) => startDrag(annotation.id, e)}
            registerEl={registerHitElement(`callout-${annotation.id}`)}
            order={highlights.length + arrows.length + i}
            isMoved={isMoved}
            isDragging={draggingId === annotation.id}
            surfaceTone={surfaceTone}
          />
        ))}
      </div>

      <div className="pointer-events-none absolute inset-0 z-20">
        {highlights.map((h, i) => (
          <HighlightLabel
            key={keyFor("hl", h.id)}
            annotation={h}
            viewport={viewport}
            order={i}
            labelRectOverride={highlightLabelRects[h.id]}
            surfaceTone={surfaceTone}
          />
        ))}
        {resolvedArrows.map(({ annotation, fromPx, toPx, isMoved }, i) => (
          <ArrowLabel
            key={keyFor("al", annotation.id)}
            annotation={annotation}
            viewport={viewport}
            order={highlights.length + i}
            fromPxOverride={fromPx}
            toPxOverride={toPx}
            isMoved={isMoved}
            isDragging={draggingId === annotation.id}
            labelRectOverride={arrowLabelRects[annotation.id]}
            surfaceTone={surfaceTone}
            onPointerDown={(e) => startDrag(annotation.id, e)}
            registerEl={registerHitElement(`arrow-${annotation.id}`)}
          />
        ))}
        {badges.map((b, i) => {
          const enableDirectClickFallback = !globalClickDismissSupported;
          const allowDirectClick =
            enableDirectClickFallback && Boolean(b.dismiss_on_click);
          return (
            <StepBadgeOverlay
              key={keyFor("sb", b.id)}
              annotation={b}
              viewport={viewport}
              order={i}
              surfaceTone={surfaceTone}
              enableDirectClickFallback={enableDirectClickFallback}
              onClickDismiss={
                allowDirectClick
                  ? () => handleDismissClickTarget(b.id)
                  : undefined
              }
              registerEl={
                allowDirectClick
                  ? registerHitElement(`badge-${b.id}`)
                  : undefined
              }
            />
          );
        })}
      </div>
    </div>
  );
}
