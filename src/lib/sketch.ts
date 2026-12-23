import { clamp, type PixelPoint, type PixelRect } from "./coords";

/**
 * Deterministic lightweight hash -> [0, 1) PRNG so hand-drawn strokes look organic
 * without jittering or shifting on re-renders.
 */
function seededRandom(seed: string): () => number {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return () => {
    h += 0x6d2b79f5;
    let t = Math.imul(h ^ (h >>> 15), 1 | h);
    t ^= t + Math.imul(t ^ (t >>> 7), 61 | t);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface SketchedArrow {
  shaftPath: string;
  wingLeftPath: string;
  wingRightPath: string;
  shaftLength: number;
  wingLength: number;
  labelAnchor: PixelPoint;
  labelTiltDeg: number;
}

/**
 * Generates an expressive hand-drawn fluorescent marker arrow:
 * - Organic curved shaft with subtle hand irregularity
 * - Two separate hand-flicked open-V arrowhead strokes meeting at `to`
 */
export function sketchArrow(
  from: PixelPoint,
  to: PixelPoint,
  curve = 0.2,
  seed = "arrow"
): SketchedArrow {
  const rand = seededRandom(seed);
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const length = Math.hypot(dx, dy) || 1;

  // Perpendicular unit vector
  const nx = -dy / length;
  const ny = dx / length;

  // Natural hand-drawn arc even when model sends curve=0
  const effectiveCurve = Math.abs(curve) < 0.03 ? (rand() > 0.5 ? 0.14 : -0.14) : curve;
  const arc = clamp(length * effectiveCurve, -150, 150);

  // Two cubic control points for subtle organic marker sweep
  const jitter1 = (rand() - 0.5) * 14;
  const jitter2 = (rand() - 0.5) * 14;

  const c1: PixelPoint = {
    x: from.x + dx * 0.34 + nx * (arc * 0.85 + jitter1),
    y: from.y + dy * 0.34 + ny * (arc * 0.85 + jitter1),
  };
  const c2: PixelPoint = {
    x: from.x + dx * 0.72 + nx * (arc * 0.75 + jitter2),
    y: from.y + dy * 0.72 + ny * (arc * 0.75 + jitter2),
  };

  // Exact arrival tangent at t = 1 is (to - c2)
  const angle = Math.atan2(to.y - c2.y, to.x - c2.x);

  // Slight pullback so thick rounded marker tip lands cleanly on `to`
  const shaftTip: PixelPoint = {
    x: to.x - Math.cos(angle) * 3,
    y: to.y - Math.sin(angle) * 3,
  };

  // Hand-drawn open-V arrowhead wings with slight inward curve
  const wingLen = clamp(length * 0.13, 18, 30);
  const spreadL = 0.44 + (rand() - 0.5) * 0.08;
  const spreadR = 0.48 + (rand() - 0.5) * 0.08;

  const leftEnd: PixelPoint = {
    x: to.x - wingLen * Math.cos(angle - spreadL),
    y: to.y - wingLen * Math.sin(angle - spreadL),
  };
  const rightEnd: PixelPoint = {
    x: to.x - wingLen * Math.cos(angle + spreadR),
    y: to.y - wingLen * Math.sin(angle + spreadR),
  };

  const leftCtrl: PixelPoint = {
    x: (to.x + leftEnd.x) / 2 + (rand() - 0.5) * 4,
    y: (to.y + leftEnd.y) / 2 + (rand() - 0.5) * 4,
  };
  const rightCtrl: PixelPoint = {
    x: (to.x + rightEnd.x) / 2 + (rand() - 0.5) * 4,
    y: (to.y + rightEnd.y) / 2 + (rand() - 0.5) * 4,
  };

  const shaftPath = `M ${from.x.toFixed(1)} ${from.y.toFixed(1)} C ${c1.x.toFixed(1)} ${c1.y.toFixed(1)}, ${c2.x.toFixed(1)} ${c2.y.toFixed(1)}, ${shaftTip.x.toFixed(1)} ${shaftTip.y.toFixed(1)}`;
  const wingLeftPath = `M ${to.x.toFixed(1)} ${to.y.toFixed(1)} Q ${leftCtrl.x.toFixed(1)} ${leftCtrl.y.toFixed(1)} ${leftEnd.x.toFixed(1)} ${leftEnd.y.toFixed(1)}`;
  const wingRightPath = `M ${to.x.toFixed(1)} ${to.y.toFixed(1)} Q ${rightCtrl.x.toFixed(1)} ${rightCtrl.y.toFixed(1)} ${rightEnd.x.toFixed(1)} ${rightEnd.y.toFixed(1)}`;

  // Place handwritten label cleanly near tail of arrow
  const labelAnchor: PixelPoint = {
    x: from.x + (rand() - 0.5) * 8,
    y: from.y - 10,
  };
  const labelTiltDeg = (rand() - 0.5) * 3.6;

  return {
    shaftPath,
    wingLeftPath,
    wingRightPath,
    shaftLength: Math.ceil(length * 1.35),
    wingLength: Math.ceil(wingLen * 1.3),
    labelAnchor,
    labelTiltDeg,
  };
}

/**
 * Generates an organic hand-sketched overlapping marker loop around a target rectangle.
 */
export function sketchCircle(rect: PixelRect, seed = "circle"): { path: string; length: number } {
  const rand = seededRandom(seed);
  const cx = rect.x + rect.w / 2;
  const cy = rect.y + rect.h / 2;
  const rx = Math.max(18, rect.w / 2 + 12);
  const ry = Math.max(18, rect.h / 2 + 10);

  const startAngle = -Math.PI * 0.65 + (rand() - 0.5) * 0.4;
  // Slightly > 2π so the marker stroke naturally overlaps like hand-circling on glass
  const totalAngle = Math.PI * 2.16;
  const steps = 28;
  const pts: PixelPoint[] = [];

  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const a = startAngle + t * totalAngle;
    // Slight organic eccentricity + gentle spiral overlap at the tail
    const wobbleR = 1 + Math.sin(a * 2.3 + rand() * 0.15) * 0.04 + (t - 0.5) * 0.06;
    const wobbleX = (rand() - 0.5) * 2.4;
    const wobbleY = (rand() - 0.5) * 2.4;
    pts.push({
      x: cx + Math.cos(a) * rx * wobbleR + wobbleX,
      y: cy + Math.sin(a) * ry * wobbleR + wobbleY,
    });
  }

  return {
    path: smoothPolylinePath(pts),
    length: Math.ceil(Math.PI * 2.2 * Math.hypot(rx, ry) * 0.78),
  };
}

/**
 * Generates a loose hand-sketched marker rectangle with natural slightly-curved edges.
 */
export function sketchBox(rect: PixelRect, seed = "box"): { path: string; length: number } {
  const rand = seededRandom(seed);
  const pad = 6;
  const x1 = rect.x - pad;
  const y1 = rect.y - pad;
  const x2 = rect.x + rect.w + pad;
  const y2 = rect.y + rect.h + pad;

  const j = () => (rand() - 0.5) * 4.5;
  const bow = () => (rand() - 0.5) * 6.5;

  const p0 = { x: x1 + j(), y: y1 + j() };
  const p1 = { x: x2 + j(), y: y1 + j() };
  const p2 = { x: x2 + j(), y: y2 + j() };
  const p3 = { x: x1 + j(), y: y2 + j() };
  // Slight hand overshoot back past start corner
  const p4 = { x: p0.x + 6 + j(), y: p0.y - 2 + j() };

  const path = [
    `M ${p0.x.toFixed(1)} ${p0.y.toFixed(1)}`,
    `Q ${((p0.x + p1.x) / 2).toFixed(1)} ${(y1 + bow()).toFixed(1)} ${p1.x.toFixed(1)} ${p1.y.toFixed(1)}`,
    `Q ${(x2 + bow()).toFixed(1)} ${((p1.y + p2.y) / 2).toFixed(1)} ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`,
    `Q ${((p2.x + p3.x) / 2).toFixed(1)} ${(y2 + bow()).toFixed(1)} ${p3.x.toFixed(1)} ${p3.y.toFixed(1)}`,
    `Q ${(x1 + bow()).toFixed(1)} ${((p3.y + p4.y) / 2).toFixed(1)} ${p4.x.toFixed(1)} ${p4.y.toFixed(1)}`,
  ].join(" ");

  return {
    path,
    length: Math.ceil((rect.w + rect.h) * 2.3),
  };
}

/**
 * Generates an expressive hand-drawn fluorescent double underline.
 */
export function sketchUnderline(
  rect: PixelRect,
  seed = "underline"
): { primaryPath: string; secondaryPath: string; length: number } {
  const rand = seededRandom(seed);
  const y = rect.y + rect.h + 6;
  const x1 = rect.x - 4;
  const x2 = rect.x + rect.w + 6;
  const midX = (x1 + x2) / 2;
  const arch = -4 + (rand() - 0.5) * 3;

  const primaryPath = `M ${x1.toFixed(1)} ${(y + 1).toFixed(1)} Q ${midX.toFixed(1)} ${(y + arch).toFixed(1)} ${x2.toFixed(1)} ${(y - 1).toFixed(1)}`;
  const secondaryPath = `M ${(x1 + rect.w * 0.08).toFixed(1)} ${(y + 8).toFixed(1)} Q ${midX.toFixed(1)} ${(y + 6 + arch * 0.5).toFixed(1)} ${(x2 - rect.w * 0.1).toFixed(1)} ${(y + 7).toFixed(1)}`;

  return {
    primaryPath,
    secondaryPath,
    length: Math.ceil((x2 - x1) * 1.2),
  };
}

function smoothPolylinePath(pts: PixelPoint[]): string {
  if (pts.length < 2) return "";
  const first = pts[0]!;
  const parts: string[] = [`M ${first.x.toFixed(1)} ${first.y.toFixed(1)}`];

  for (let i = 1; i < pts.length - 1; i++) {
    const curr = pts[i]!;
    const next = pts[i + 1]!;
    const mx = (curr.x + next.x) / 2;
    const my = (curr.y + next.y) / 2;
    parts.push(`Q ${curr.x.toFixed(1)} ${curr.y.toFixed(1)} ${mx.toFixed(1)} ${my.toFixed(1)}`);
  }

  const last = pts[pts.length - 1]!;
  parts.push(`L ${last.x.toFixed(1)} ${last.y.toFixed(1)}`);
  return parts.join(" ");
}
