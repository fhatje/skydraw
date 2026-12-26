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

function fmt(n: number): string {
  return n.toFixed(1);
}

/**
 * Converts a sequence of points into a silky-smooth C¹-continuous cubic Bézier SVG path
 * using uniform Catmull-Rom tangents (zero angular corners or polygon kinks).
 *
 * Accepts optional phantom neighbor points `prevAnchor` (before `pts[0]`) and
 * `nextAnchor` (after `pts[pts.length - 1]`) so open curves and spiral-overlapping
 * loops preserve exact tangent continuity at both ends.
 */
function catmullRomToCubicPath(
  pts: PixelPoint[],
  prevAnchor?: PixelPoint,
  nextAnchor?: PixelPoint
): string {
  if (pts.length < 2) return "";
  const first = pts[0]!;
  const second = pts[1]!;
  const last = pts[pts.length - 1]!;
  const beforeLast = pts[pts.length - 2]!;

  const pPrev = prevAnchor ?? {
    x: 2 * first.x - second.x,
    y: 2 * first.y - second.y,
  };
  const pNext = nextAnchor ?? {
    x: 2 * last.x - beforeLast.x,
    y: 2 * last.y - beforeLast.y,
  };

  const ext = [pPrev, ...pts, pNext];
  const parts: string[] = [`M ${fmt(first.x)} ${fmt(first.y)}`];

  for (let i = 1; i < ext.length - 2; i++) {
    const p0 = ext[i - 1]!;
    const p1 = ext[i]!;
    const p2 = ext[i + 1]!;
    const p3 = ext[i + 2]!;

    const c1x = p1.x + (p2.x - p0.x) / 6;
    const c1y = p1.y + (p2.y - p0.y) / 6;
    const c2x = p2.x - (p3.x - p1.x) / 6;
    const c2y = p2.y - (p3.y - p1.y) / 6;

    parts.push(
      `C ${fmt(c1x)} ${fmt(c1y)}, ${fmt(c2x)} ${fmt(c2y)}, ${fmt(p2.x)} ${fmt(p2.y)}`
    );
  }

  return parts.join(" ");
}

function polylineLength(pts: PixelPoint[]): number {
  let total = 0;
  for (let i = 1; i < pts.length; i++) {
    const prev = pts[i - 1]!;
    const curr = pts[i]!;
    total += Math.hypot(curr.x - prev.x, curr.y - prev.y);
  }
  return total;
}

export interface SketchedArrow {
  shaftPath: string;
  shaftSecondaryPath: string;
  wingLeftPath: string;
  wingLeftSecondaryPath: string;
  wingRightPath: string;
  wingRightSecondaryPath: string;
  shaftLength: number;
  wingLength: number;
  labelAnchor: PixelPoint;
  labelTiltDeg: number;
}

/**
 * Generates an Excalidraw-grade 2-pass hand-drawn arrow:
 * - Graceful sweeping cubic Bézier primary shaft + delicate offset second sketch pass
 * - Crisp open-V arrowhead wings (26°–29° spread) with smooth inward bend + subtle second pass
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
  const effectiveCurve =
    Math.abs(curve) < 0.03 ? (rand() > 0.5 ? 0.14 : -0.14) : curve;
  const arc = clamp(length * effectiveCurve, -145, 145);

  // Subtle organic marker sweep scaled smoothly to arrow length
  const jitterAmp = clamp(length * 0.025, 3, 9.5);
  const jitter1 = (rand() - 0.5) * jitterAmp;
  const jitter2 = (rand() - 0.5) * jitterAmp;

  const c1: PixelPoint = {
    x: from.x + dx * 0.34 + nx * (arc * 0.84 + jitter1),
    y: from.y + dy * 0.34 + ny * (arc * 0.84 + jitter1),
  };
  const c2: PixelPoint = {
    x: from.x + dx * 0.72 + nx * (arc * 0.74 + jitter2),
    y: from.y + dy * 0.72 + ny * (arc * 0.74 + jitter2),
  };

  // Exact arrival tangent at t = 1 is (to - c2)
  const angle = Math.atan2(to.y - c2.y, to.x - c2.x);
  const ux = Math.cos(angle);
  const uy = Math.sin(angle);
  const tipNx = -uy;
  const tipNy = ux;

  // Slight pullback so rounded marker tip lands cleanly on `to`
  const shaftTip: PixelPoint = {
    x: to.x - ux * 2.6,
    y: to.y - uy * 2.6,
  };

  const shaftPath = `M ${fmt(from.x)} ${fmt(from.y)} C ${fmt(c1.x)} ${fmt(c1.y)}, ${fmt(c2.x)} ${fmt(c2.y)}, ${fmt(shaftTip.x)} ${fmt(shaftTip.y)}`;

  // Delicate offset 2nd pass for authentic Excalidraw hand-sketched depth
  const secOff = clamp(length * 0.008, 1.3, 2.8);
  const secSign = rand() > 0.5 ? 1 : -1;
  const sFrom: PixelPoint = {
    x: from.x + nx * secSign * secOff * 0.8 + (rand() - 0.5) * 1.4,
    y: from.y + ny * secSign * secOff * 0.8 + (rand() - 0.5) * 1.4,
  };
  const sC1: PixelPoint = {
    x: c1.x + nx * secSign * secOff * 1.25 + (rand() - 0.5) * 2.2,
    y: c1.y + ny * secSign * secOff * 1.25 + (rand() - 0.5) * 2.2,
  };
  const sC2: PixelPoint = {
    x: c2.x - nx * secSign * secOff * 0.9 + (rand() - 0.5) * 2.2,
    y: c2.y - ny * secSign * secOff * 0.9 + (rand() - 0.5) * 2.2,
  };
  const sTip: PixelPoint = {
    x: shaftTip.x + tipNx * secSign * secOff * 0.55 - ux * 1.2,
    y: shaftTip.y + tipNy * secSign * secOff * 0.55 - uy * 1.2,
  };
  const shaftSecondaryPath = `M ${fmt(sFrom.x)} ${fmt(sFrom.y)} C ${fmt(sC1.x)} ${fmt(sC1.y)}, ${fmt(sC2.x)} ${fmt(sC2.y)}, ${fmt(sTip.x)} ${fmt(sTip.y)}`;

  // Crisp Excalidraw open-V arrowhead wings (~26°–29° spread) with smooth inward bend
  const wingLen = clamp(length * 0.12, 16, 28);
  const spreadL = 0.46 + (rand() - 0.5) * 0.045; // ~26.4° ± 1.3°
  const spreadR = 0.48 + (rand() - 0.5) * 0.045; // ~27.5° ± 1.3°

  const leftEnd: PixelPoint = {
    x: to.x - wingLen * Math.cos(angle - spreadL),
    y: to.y - wingLen * Math.sin(angle - spreadL),
  };
  const rightEnd: PixelPoint = {
    x: to.x - wingLen * Math.cos(angle + spreadR),
    y: to.y - wingLen * Math.sin(angle + spreadR),
  };

  // Smooth slight inward bend toward the shaft axis
  const bendAmp = clamp(wingLen * 0.11, 1.8, 3.0);
  const leftCtrl: PixelPoint = {
    x: (to.x + leftEnd.x) / 2 + tipNx * bendAmp + (rand() - 0.5) * 0.9,
    y: (to.y + leftEnd.y) / 2 + tipNy * bendAmp + (rand() - 0.5) * 0.9,
  };
  const rightCtrl: PixelPoint = {
    x: (to.x + rightEnd.x) / 2 - tipNx * bendAmp + (rand() - 0.5) * 0.9,
    y: (to.y + rightEnd.y) / 2 - tipNy * bendAmp + (rand() - 0.5) * 0.9,
  };

  const wingLeftPath = `M ${fmt(to.x)} ${fmt(to.y)} Q ${fmt(leftCtrl.x)} ${fmt(leftCtrl.y)} ${fmt(leftEnd.x)} ${fmt(leftEnd.y)}`;
  const wingRightPath = `M ${fmt(to.x)} ${fmt(to.y)} Q ${fmt(rightCtrl.x)} ${fmt(rightCtrl.y)} ${fmt(rightEnd.x)} ${fmt(rightEnd.y)}`;

  // Subtle 2nd pass on arrowhead wings
  const wOff = 1.25;
  const wingLeftSecondaryPath = `M ${fmt(to.x - ux * 1.0 + tipNx * 0.6)} ${fmt(to.y - uy * 1.0 + tipNy * 0.6)} Q ${fmt(leftCtrl.x + tipNx * wOff)} ${fmt(leftCtrl.y + tipNy * wOff)} ${fmt(leftEnd.x + tipNx * wOff * 0.8 + ux * 1.2)} ${fmt(leftEnd.y + tipNy * wOff * 0.8 + uy * 1.2)}`;
  const wingRightSecondaryPath = `M ${fmt(to.x - ux * 1.0 - tipNx * 0.6)} ${fmt(to.y - uy * 1.0 - tipNy * 0.6)} Q ${fmt(rightCtrl.x - tipNx * wOff)} ${fmt(rightCtrl.y - tipNy * wOff)} ${fmt(rightEnd.x - tipNx * wOff * 0.8 + ux * 1.2)} ${fmt(rightEnd.y - tipNy * wOff * 0.8 + uy * 1.2)}`;

  // Place handwritten label cleanly near tail of arrow
  const labelAnchor: PixelPoint = {
    x: from.x + (rand() - 0.5) * 6,
    y: from.y - 10,
  };
  const labelTiltDeg = (rand() - 0.5) * 3.2;

  return {
    shaftPath,
    shaftSecondaryPath,
    wingLeftPath,
    wingLeftSecondaryPath,
    wingRightPath,
    wingRightSecondaryPath,
    shaftLength: Math.ceil(length * 1.38),
    wingLength: Math.ceil(wingLen * 1.35),
    labelAnchor,
    labelTiltDeg,
  };
}

export interface SketchedCircleOptions {
  padX?: number;
  padY?: number;
}

export interface SketchedCircle {
  /** Primary stroke path (alias of `primaryPath` for backwards compatibility). */
  path: string;
  primaryPath: string;
  secondaryPath: string;
  length: number;
}

/**
 * Generates an Excalidraw-grade 2-pass hand-sketched ellipse/circle using
 * C¹-continuous Catmull-Rom-to-Cubic-Bézier splines with gentle low-frequency
 * harmonic modulation and subtle spiral overlap (zero polygon corners!).
 */
export function sketchCircle(
  rect: PixelRect,
  seed = "circle",
  options?: SketchedCircleOptions
): SketchedCircle {
  const rand = seededRandom(seed);
  const padX = options?.padX ?? 12;
  const padY = options?.padY ?? 10;
  const cx = rect.x + rect.w / 2;
  const cy = rect.y + rect.h / 2;
  const rx = Math.max(16, rect.w / 2 + padX);
  const ry = Math.max(16, rect.h / 2 + padY);

  const buildLoop = (
    centerX: number,
    centerY: number,
    radX: number,
    radY: number,
    startAngle: number,
    totalAngle: number,
    steps: number,
    p1: number,
    p2: number,
    spiralTaper: number
  ): { path: string; pts: PixelPoint[] } => {
    const sample = (t: number): PixelPoint => {
      const a = startAngle + t * totalAngle;
      const harmonic =
        1 + Math.sin(2 * a + p1) * 0.024 + Math.cos(3 * a + p2) * 0.014;
      const spiral = 1 + (t - 0.5) * spiralTaper;
      const rScale = harmonic * spiral;
      return {
        x: centerX + Math.cos(a) * radX * rScale,
        y: centerY + Math.sin(a) * radY * rScale,
      };
    };

    const pts: PixelPoint[] = [];
    for (let i = 0; i <= steps; i++) {
      pts.push(sample(i / steps));
    }
    const prevAnchor = sample(-1 / steps);
    const nextAnchor = sample(1 + 1 / steps);
    return {
      path: catmullRomToCubicPath(pts, prevAnchor, nextAnchor),
      pts,
    };
  };

  const steps = 16;
  const startAngle = -Math.PI * 0.62 + (rand() - 0.5) * 0.5;
  const p1 = rand() * Math.PI * 2;
  const p2 = rand() * Math.PI * 2;

  // Primary loop: ~378° graceful spiral overlap
  const primary = buildLoop(
    cx,
    cy,
    rx,
    ry,
    startAngle,
    (378 * Math.PI) / 180,
    steps,
    p1,
    p2,
    0.036
  );

  // Secondary sketch pass: ~364° gently offset for authentic 2-pass Excalidraw feel
  const off = clamp(Math.min(rx, ry) * 0.052, 1.0, 2.6);
  const shiftAngle = rand() * Math.PI * 2;
  const p3 = p1 + 1.1 + rand() * 1.4;
  const p4 = p2 + 1.3 + rand() * 1.4;
  const secondary = buildLoop(
    cx + Math.cos(shiftAngle) * off * 0.78,
    cy + Math.sin(shiftAngle) * off * 0.78,
    rx + (rand() > 0.5 ? 1 : -1) * off * 0.48,
    ry + (rand() > 0.5 ? 1 : -1) * off * 0.48,
    startAngle + 0.42 + (rand() - 0.5) * 0.35,
    (364 * Math.PI) / 180,
    steps,
    p3,
    p4,
    0.02
  );

  return {
    path: primary.path,
    primaryPath: primary.path,
    secondaryPath: secondary.path,
    length: Math.ceil(polylineLength(primary.pts) * 1.08),
  };
}

export interface SketchedBox {
  /** Primary stroke path (alias of `primaryPath` for backwards compatibility). */
  path: string;
  primaryPath: string;
  secondaryPath: string;
  length: number;
}

/**
 * Generates an Excalidraw-grade 2-pass hand-sketched rounded rectangle with
 * soft cubic corners (`r = clamp(min(w, h) * 0.18, 7, 16)`) and gently bowed organic cubic edges.
 */
export function sketchBox(rect: PixelRect, seed = "box"): SketchedBox {
  const rand = seededRandom(seed);
  const pad = 6;
  const x1 = rect.x - pad;
  const y1 = rect.y - pad;
  const x2 = rect.x + rect.w + pad;
  const y2 = rect.y + rect.h + pad;
  const w = Math.max(20, x2 - x1);
  const h = Math.max(20, y2 - y1);
  const r = clamp(Math.min(w, h) * 0.18, 7, 16);

  const buildPass = (offsetScale: number, overlapPx: number): string => {
    const j = () => (rand() - 0.5) * 1.5 * offsetScale;
    const ox =
      offsetScale > 1 ? (rand() > 0.5 ? 1 : -1) * (1.5 + rand() * 1.1) : 0;
    const oy =
      offsetScale > 1 ? (rand() > 0.5 ? 1 : -1) * (1.5 + rand() * 1.1) : 0;

    const bx1 = x1 + ox;
    const by1 = y1 + oy;
    const bx2 = x2 + ox;
    const by2 = y2 + oy;

    const spanX = Math.max(8, w - 2 * r);
    const spanY = Math.max(8, h - 2 * r);
    const bowX = clamp(spanY * 0.014, 0.7, 2.2);
    const bowY = clamp(spanX * 0.011, 0.7, 2.2);
    const k = 0.5523 * r;

    // Corner tangent endpoints with subtle hand irregularity
    const tlH = { x: bx1 + r + j() * 0.3, y: by1 + j() * 0.4 };
    const trH = { x: bx2 - r + j() * 0.3, y: by1 + j() * 0.4 };
    const trV = { x: bx2 + j() * 0.4, y: by1 + r + j() * 0.3 };
    const brV = { x: bx2 + j() * 0.4, y: by2 - r + j() * 0.3 };
    const brH = { x: bx2 - r + j() * 0.3, y: by2 + j() * 0.4 };
    const blH = { x: bx1 + r + j() * 0.3, y: by2 + j() * 0.4 };
    const blV = { x: bx1 + j() * 0.4, y: by2 - r + j() * 0.3 };
    const tlV = { x: bx1 + j() * 0.4, y: by1 + r + j() * 0.3 };

    const topBow = (rand() - 0.5) * 2 * bowY;
    const rightBow = (rand() - 0.5) * 2 * bowX;
    const bottomBow = (rand() - 0.5) * 2 * bowY;
    const leftBow = (rand() - 0.5) * 2 * bowX;

    const segments = [
      `M ${fmt(tlH.x)} ${fmt(tlH.y)}`,
      // Top organic edge
      `C ${fmt(tlH.x + spanX * 0.34)} ${fmt(by1 + topBow)}, ${fmt(tlH.x + spanX * 0.66)} ${fmt(by1 + topBow * 0.7)}, ${fmt(trH.x)} ${fmt(trH.y)}`,
      // Top-right rounded corner
      `C ${fmt(trH.x + k)} ${fmt(trH.y)}, ${fmt(trV.x)} ${fmt(trV.y - k)}, ${fmt(trV.x)} ${fmt(trV.y)}`,
      // Right organic edge
      `C ${fmt(bx2 + rightBow)} ${fmt(trV.y + spanY * 0.34)}, ${fmt(bx2 + rightBow * 0.7)} ${fmt(trV.y + spanY * 0.66)}, ${fmt(brV.x)} ${fmt(brV.y)}`,
      // Bottom-right rounded corner
      `C ${fmt(brV.x)} ${fmt(brV.y + k)}, ${fmt(brH.x + k)} ${fmt(brH.y)}, ${fmt(brH.x)} ${fmt(brH.y)}`,
      // Bottom organic edge
      `C ${fmt(blH.x + spanX * 0.66)} ${fmt(by2 + bottomBow)}, ${fmt(blH.x + spanX * 0.34)} ${fmt(by2 + bottomBow * 0.7)}, ${fmt(blH.x)} ${fmt(blH.y)}`,
      // Bottom-left rounded corner
      `C ${fmt(blH.x - k)} ${fmt(blH.y)}, ${fmt(blV.x)} ${fmt(blV.y + k)}, ${fmt(blV.x)} ${fmt(blV.y)}`,
      // Left organic edge
      `C ${fmt(bx1 + leftBow)} ${fmt(tlV.y + spanY * 0.66)}, ${fmt(bx1 + leftBow * 0.7)} ${fmt(tlV.y + spanY * 0.34)}, ${fmt(tlV.x)} ${fmt(tlV.y)}`,
      // Top-left rounded corner cleanly returning to tlH
      `C ${fmt(tlV.x)} ${fmt(tlV.y - k)}, ${fmt(tlH.x - k)} ${fmt(tlH.y)}, ${fmt(tlH.x)} ${fmt(tlH.y)}`,
    ];

    if (overlapPx > 0.5) {
      const ovX = tlH.x + Math.min(overlapPx, spanX * 0.3);
      const ovY = tlH.y + (rand() - 0.5) * 1.1;
      segments.push(
        `Q ${fmt((tlH.x + ovX) / 2)} ${fmt(tlH.y + topBow * 0.25)} ${fmt(ovX)} ${fmt(ovY)}`
      );
    }

    return segments.join(" ");
  };

  const primaryPath = buildPass(1.0, 6.0);
  const secondaryPath = buildPass(1.65, 2.0);

  return {
    path: primaryPath,
    primaryPath,
    secondaryPath,
    length: Math.ceil((w + h) * 2.15),
  };
}

export interface SketchedUnderline {
  primaryPath: string;
  secondaryPath: string;
  length: number;
}

/**
 * Generates an expressive smooth cubic Bézier double-stroke marker underline.
 */
export function sketchUnderline(
  rect: PixelRect,
  seed = "underline"
): SketchedUnderline {
  const rand = seededRandom(seed);
  const y = rect.y + rect.h + 6;
  const x1 = rect.x - 4;
  const x2 = rect.x + rect.w + 6;
  const span = Math.max(20, x2 - x1);
  const arch1 = -3.6 + (rand() - 0.5) * 2.4;
  const arch2 = -2.0 + (rand() - 0.5) * 2.2;

  const primaryPath = [
    `M ${fmt(x1)} ${fmt(y + 1.2)}`,
    `C ${fmt(x1 + span * 0.32)} ${fmt(y + arch1)}, ${fmt(x1 + span * 0.68)} ${fmt(y + arch1 * 0.65)}, ${fmt(x2)} ${fmt(y - 0.8)}`,
  ].join(" ");

  const sx1 = x1 + span * 0.06;
  const sx2 = x2 - span * 0.08;
  const sSpan = Math.max(16, sx2 - sx1);
  const secondaryPath = [
    `M ${fmt(sx1)} ${fmt(y + 7.2)}`,
    `C ${fmt(sx1 + sSpan * 0.35)} ${fmt(y + 6.4 + arch2)}, ${fmt(sx1 + sSpan * 0.72)} ${fmt(y + 5.8 + arch2 * 0.5)}, ${fmt(sx2)} ${fmt(y + 6.5)}`,
  ].join(" ");

  return {
    primaryPath,
    secondaryPath,
    length: Math.ceil(span * 1.18),
  };
}
