import { clamp, type PixelPoint, type PixelRect, type ViewportSize } from "./coords";

export interface CalloutPlacementInput {
  preferred: PixelPoint;
  width: number;
  estimatedHeight: number;
  viewport: ViewportSize;
  /** Marked targets / critical screen regions that must NEVER be covered. */
  obstacles: PixelRect[];
  /** Secondary regions (other notes / labels) to spread cleanly away from. */
  softObstacles?: PixelRect[];
  /** Optional anchor point the callout explains (keeps note reasonably nearby without overlapping). */
  anchor?: PixelPoint | null;
  margin?: number;
}

export interface LabelPlacementInput {
  /** Desired center-x and bottom-y (or top-left) reference point. */
  preferredCenter: PixelPoint;
  width: number;
  height: number;
  viewport: ViewportSize;
  targetObstacles: PixelRect[];
  softObstacles?: PixelRect[];
  margin?: number;
}

export function inflateRect(r: PixelRect, pad: number): PixelRect {
  return {
    x: r.x - pad,
    y: r.y - pad,
    w: r.w + pad * 2,
    h: r.h + pad * 2,
  };
}

export function pointObstacle(
  pt: PixelPoint,
  halfW: number,
  halfH: number
): PixelRect {
  return {
    x: pt.x - halfW,
    y: pt.y - halfH,
    w: halfW * 2,
    h: halfH * 2,
  };
}

export function promptBarSafeRect(viewport: ViewportSize): PixelRect {
  const w = Math.min(820, viewport.width - 32);
  return {
    x: (viewport.width - w) / 2,
    y: 0,
    w,
    h: 172,
  };
}

export function overlapArea(a: PixelRect, b: PixelRect): number {
  const xOverlap = Math.max(
    0,
    Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)
  );
  const yOverlap = Math.max(
    0,
    Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y)
  );
  return xOverlap * yOverlap;
}

function clampToViewport(
  x: number,
  y: number,
  w: number,
  h: number,
  viewport: ViewportSize,
  margin: number
): PixelRect {
  const safeW = Math.min(w, Math.max(200, viewport.width - margin * 2));
  const safeH = Math.min(h, Math.max(80, viewport.height - margin * 2));
  const maxX = Math.max(margin, viewport.width - safeW - margin);
  const maxY = Math.max(margin, viewport.height - safeH - margin);
  return {
    x: clamp(x, margin, maxX),
    y: clamp(y, margin, maxY),
    w: safeW,
    h: safeH,
  };
}

function rectCenter(r: PixelRect): PixelPoint {
  return { x: r.x + r.w / 2, y: r.y + r.h / 2 };
}

/**
 * Places a callout note strictly inside the viewport, spreading notes intelligently
 * into open screen space while strictly avoiding marked targets, arrow tips, highlights,
 * step badges, the floating prompt bar, and other notes.
 */
export function resolveCalloutRect(input: CalloutPlacementInput): PixelRect {
  const {
    preferred,
    width,
    estimatedHeight,
    viewport,
    obstacles,
    softObstacles = [],
    anchor = null,
    margin = 24,
  } = input;

  const base = clampToViewport(
    preferred.x,
    preferred.y,
    width,
    estimatedHeight,
    viewport,
    margin
  );

  const hardObstacles = [...obstacles, promptBarSafeRect(viewport)];

  const scoreRect = (rect: PixelRect): number => {
    const hardOverlap = hardObstacles.reduce(
      (acc, obs) => acc + overlapArea(rect, obs),
      0
    );
    const softOverlap = softObstacles.reduce(
      (acc, obs) => acc + overlapArea(rect, obs),
      0
    );
    const distPreferred = Math.hypot(rect.x - base.x, rect.y - base.y);
    const distAnchor = anchor
      ? Math.hypot(
          rectCenter(rect).x - anchor.x,
          rectCenter(rect).y - anchor.y
        ) * 0.38
      : 0;
    return hardOverlap * 4000 + softOverlap * 1500 + distPreferred + distAnchor;
  };

  if (
    hardObstacles.every((o) => overlapArea(base, o) === 0) &&
    softObstacles.every((o) => overlapArea(base, o) === 0)
  ) {
    return base;
  }

  const candidates: PixelRect[] = [base];
  const w = base.w;
  const h = base.h;

  // 1) Local radial offsets around preferred position
  const stepX = w * 0.55 + 24;
  const stepY = h * 0.55 + 24;
  const offsets: Array<[number, number]> = [
    [stepX, 0],
    [-stepX, 0],
    [0, stepY],
    [0, -stepY],
    [stepX, stepY * 0.5],
    [-stepX, stepY * 0.5],
    [stepX, -stepY * 0.5],
    [-stepX, -stepY * 0.5],
    [w + 32, 0],
    [-(w + 32), 0],
    [0, h + 32],
    [0, -(h + 32)],
  ];
  for (const [dx, dy] of offsets) {
    candidates.push(
      clampToViewport(preferred.x + dx, preferred.y + dy, w, h, viewport, margin)
    );
  }

  // 2) Flanking positions around every obstacle (right, left, below, above)
  const clearance = 26;
  for (const obs of [...obstacles, ...softObstacles]) {
    candidates.push(
      clampToViewport(obs.x + obs.w + clearance, obs.y, w, h, viewport, margin),
      clampToViewport(obs.x - w - clearance, obs.y, w, h, viewport, margin),
      clampToViewport(obs.x, obs.y + obs.h + clearance, w, h, viewport, margin),
      clampToViewport(obs.x, obs.y - h - clearance, w, h, viewport, margin),
      clampToViewport(
        obs.x + obs.w + clearance,
        obs.y + obs.h - h,
        w,
        h,
        viewport,
        margin
      ),
      clampToViewport(
        obs.x - w - clearance,
        obs.y + obs.h - h,
        w,
        h,
        viewport,
        margin
      )
    );
  }

  // 3) Whole-screen smart grid across open margins & quadrants so notes NEVER get trapped
  const usableW = Math.max(1, viewport.width - w - margin * 2);
  const usableH = Math.max(1, viewport.height - h - margin * 2);
  const cols = [0, 0.25, 0.5, 0.75, 1];
  const rows = [0.16, 0.42, 0.7, 1];
  for (const rx of cols) {
    for (const ry of rows) {
      candidates.push(
        clampToViewport(
          margin + usableW * rx,
          margin + usableH * ry,
          w,
          h,
          viewport,
          margin
        )
      );
    }
  }

  let best = base;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const cand of candidates) {
    const score = scoreRect(cand);
    if (score < bestScore) {
      bestScore = score;
      best = cand;
    }
  }
  return best;
}

/**
 * Places a floating handwritten arrow/highlight label strictly inside the viewport
 * and clear of all marked targets, prompt bar, callouts, and other labels.
 */
export function resolveFloatingLabelRect(
  input: LabelPlacementInput
): PixelRect {
  const {
    preferredCenter,
    width,
    height,
    viewport,
    targetObstacles,
    softObstacles = [],
    margin = 20,
  } = input;

  const topLeftFromCenter = (cx: number, cy: number) =>
    clampToViewport(
      cx - width / 2,
      cy - height / 2,
      width,
      height,
      viewport,
      margin
    );

  const base = topLeftFromCenter(preferredCenter.x, preferredCenter.y);
  // Reserve ~10px extra clearance around the prompt bar so slightly rotated labels never clip it
  const promptSafe = inflateRect(promptBarSafeRect(viewport), 10);
  const hard = [...targetObstacles, promptSafe];

  const score = (rect: PixelRect) => {
    const hardOv = hard.reduce((acc, o) => acc + overlapArea(rect, o), 0);
    const softOv = softObstacles.reduce(
      (acc, o) => acc + overlapArea(rect, o),
      0
    );
    const dist = Math.hypot(rect.x - base.x, rect.y - base.y);
    const farPenalty = Math.max(0, dist - 220) * 40;
    return hardOv * 5000 + softOv * 1500 + dist + farPenalty;
  };

  if (
    hard.every((o) => overlapArea(base, o) === 0) &&
    softObstacles.every((o) => overlapArea(base, o) === 0)
  ) {
    return base;
  }

  const candidates: PixelRect[] = [base];
  const shifts: Array<[number, number]> = [
    [0, -(height + 16)],
    [0, height + 16],
    [-(width * 0.65), 0],
    [width * 0.65, 0],
    [-(width * 0.65), -(height + 14)],
    [width * 0.65, -(height + 14)],
    [-(width * 0.65), height + 14],
    [width * 0.65, height + 14],
    [0, -(height * 2 + 24)],
    [0, height * 2 + 24],
    [-(width + 24), 0],
    [width + 24, 0],
  ];
  for (const [dx, dy] of shifts) {
    candidates.push(
      topLeftFromCenter(preferredCenter.x + dx, preferredCenter.y + dy)
    );
  }

  // Only flank obstacles that actually intersect or sit within 160px of preferredCenter,
  // preventing labels from teleporting across the screen to distant targets.
  const nearbyObstacles = [...targetObstacles, ...softObstacles, promptSafe].filter(
    (obs) => pointToRectDistance(preferredCenter, obs) <= 160
  );
  for (const obs of nearbyObstacles) {
    const centeredX = preferredCenter.x - width / 2;
    const centeredY = preferredCenter.y - height / 2;
    candidates.push(
      clampToViewport(centeredX, obs.y - height - 16, width, height, viewport, margin),
      clampToViewport(centeredX, obs.y + obs.h + 16, width, height, viewport, margin),
      clampToViewport(obs.x - width - 16, centeredY, width, height, viewport, margin),
      clampToViewport(obs.x + obs.w + 16, centeredY, width, height, viewport, margin),
      clampToViewport(obs.x, obs.y - height - 16, width, height, viewport, margin),
      clampToViewport(obs.x, obs.y + obs.h + 16, width, height, viewport, margin),
      clampToViewport(obs.x - width - 16, obs.y, width, height, viewport, margin),
      clampToViewport(obs.x + obs.w + 16, obs.y, width, height, viewport, margin)
    );
  }

  let best = base;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const cand of candidates) {
    const s = score(cand);
    if (s < bestScore) {
      bestScore = s;
      best = cand;
    }
  }
  return best;
}

/**
 * Finds the point on a card's perimeter closest to a screen anchor for clean leader lines.
 */
export function nearestEdgePoint(rect: PixelRect, target: PixelPoint): PixelPoint {
  const insideX = target.x >= rect.x && target.x <= rect.x + rect.w;
  const insideY = target.y >= rect.y && target.y <= rect.y + rect.h;

  // For any point outside the rectangle, clamping to the rect bounds yields the exact nearest edge point.
  if (!insideX || !insideY) {
    return {
      x: clamp(target.x, rect.x, rect.x + rect.w),
      y: clamp(target.y, rect.y, rect.y + rect.h),
    };
  }

  // Point is strictly inside: project to the closest edge.
  const dLeft = target.x - rect.x;
  const dRight = rect.x + rect.w - target.x;
  const dTop = target.y - rect.y;
  const dBottom = rect.y + rect.h - target.y;

  const min = Math.min(dLeft, dRight, dTop, dBottom);
  if (min === dLeft) return { x: rect.x, y: target.y };
  if (min === dRight) return { x: rect.x + rect.w, y: target.y };
  if (min === dTop) return { x: target.x, y: rect.y };
  return { x: target.x, y: rect.y + rect.h };
}

/** Euclidean distance from a point to a rectangle (0 if inside). */
function pointToRectDistance(pt: PixelPoint, rect: PixelRect): number {
  const dx = Math.max(rect.x - pt.x, 0, pt.x - (rect.x + rect.w));
  const dy = Math.max(rect.y - pt.y, 0, pt.y - (rect.y + rect.h));
  return Math.hypot(dx, dy);
}

/**
 * If an arrow tip lands inside (or within `proximityPx` of) a Highlight rectangle, snaps the
 * rendered tip cleanly onto the outer edge of `inflateRect(hRect, pad)` facing `fromPx`.
 * When multiple highlights match (e.g. a whole table row + a nested cell), prefers the
 * smallest (most specific) highlight so target numbers and button labels remain 100% readable.
 */
export function snapArrowTipToHighlightEdge(
  fromPx: PixelPoint,
  toPx: PixelPoint,
  highlightRects: PixelRect[],
  pad = 7,
  proximityPx = 12
): PixelPoint {
  let bestRect: PixelRect | null = null;
  let bestArea = Number.POSITIVE_INFINITY;

  for (const hRect of highlightRects) {
    if (hRect.w <= 0 || hRect.h <= 0) continue;
    if (pointToRectDistance(toPx, hRect) <= proximityPx) {
      const area = hRect.w * hRect.h;
      if (area < bestArea) {
        bestArea = area;
        bestRect = hRect;
      }
    }
  }

  if (!bestRect) return toPx;

  const inflated = inflateRect(bestRect, pad);
  const fromInside =
    fromPx.x >= inflated.x &&
    fromPx.x <= inflated.x + inflated.w &&
    fromPx.y >= inflated.y &&
    fromPx.y <= inflated.y + inflated.h;

  if (fromInside) {
    return toPx;
  }

  return nearestEdgePoint(inflated, fromPx);
}
