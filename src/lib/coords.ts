import type { NormalizedPoint, NormalizedRect } from "@/schema/annotations";

export interface ViewportSize {
  width: number;
  height: number;
}

export interface PixelPoint {
  x: number;
  y: number;
}

export interface PixelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/**
 * Maps a normalized [0..1000] point onto logical viewport pixels.
 */
export function toPixelPoint(
  point: NormalizedPoint,
  viewport: ViewportSize
): PixelPoint {
  return {
    x: (clamp(point.x, 0, 1000) / 1000) * viewport.width,
    y: (clamp(point.y, 0, 1000) / 1000) * viewport.height,
  };
}

/**
 * Maps a normalized [0..1000] rect onto logical viewport pixels.
 */
export function toPixelRect(
  rect: NormalizedRect,
  viewport: ViewportSize
): PixelRect {
  const x = (clamp(rect.x, 0, 1000) / 1000) * viewport.width;
  const y = (clamp(rect.y, 0, 1000) / 1000) * viewport.height;
  const w = (clamp(rect.w, 0, 1000) / 1000) * viewport.width;
  const h = (clamp(rect.h, 0, 1000) / 1000) * viewport.height;
  return { x, y, w, h };
}

/**
 * Computes a quadratic Bézier curve control point and arrowhead geometry
 * for a natural marker-style curved arrow.
 */
export function computeArrowGeometry(
  from: PixelPoint,
  to: PixelPoint,
  curve = 0.18
) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.hypot(dx, dy) || 1;

  // Perpendicular unit vector
  const nx = -dy / length;
  const ny = dx / length;

  // Clamp arc bulge so very long arrows don't swing wildly off-screen
  const arcOffset = clamp(length * curve, -140, 140);
  const cx = (from.x + to.x) / 2 + nx * arcOffset;
  const cy = (from.y + to.y) / 2 + ny * arcOffset;

  // Exact tangent at t = 1 is (to - control)
  const tx = to.x - cx;
  const ty = to.y - cy;
  const angle = Math.atan2(ty, tx);

  // Pull shaft end slightly back so the thick rounded stroke never pokes through the tip
  const tipPullback = 10;
  const shaftEnd: PixelPoint = {
    x: to.x - Math.cos(angle) * tipPullback,
    y: to.y - Math.sin(angle) * tipPullback,
  };

  // Midpoint on quadratic Bézier (t = 0.35 near tail so label stays away from target)
  const t = 0.25;
  const omt = 1 - t;
  const labelAnchor: PixelPoint = {
    x: omt * omt * from.x + 2 * omt * t * cx + t * t * to.x,
    y: omt * omt * from.y + 2 * omt * t * cy + t * t * to.y,
  };

  // Sculpted arrowhead points
  const headLen = 20;
  const headSpread = 0.46; // radians
  const leftWing: PixelPoint = {
    x: to.x - headLen * Math.cos(angle - headSpread),
    y: to.y - headLen * Math.sin(angle - headSpread),
  };
  const rightWing: PixelPoint = {
    x: to.x - headLen * Math.cos(angle + headSpread),
    y: to.y - headLen * Math.sin(angle + headSpread),
  };
  const notch: PixelPoint = {
    x: to.x - (headLen * 0.68) * Math.cos(angle),
    y: to.y - (headLen * 0.68) * Math.sin(angle),
  };

  const shaftPath = `M ${from.x.toFixed(1)} ${from.y.toFixed(1)} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${shaftEnd.x.toFixed(1)} ${shaftEnd.y.toFixed(1)}`;
  const headPath = `M ${to.x.toFixed(1)} ${to.y.toFixed(1)} L ${leftWing.x.toFixed(1)} ${leftWing.y.toFixed(1)} L ${notch.x.toFixed(1)} ${notch.y.toFixed(1)} L ${rightWing.x.toFixed(1)} ${rightWing.y.toFixed(1)} Z`;

  return {
    control: { x: cx, y: cy },
    shaftPath,
    headPath,
    labelAnchor,
    approxLength: Math.ceil(length * 1.3),
  };
}
