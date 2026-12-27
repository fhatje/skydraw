import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { HighlightLabel } from "@/components/annotations/HighlightOverlay";
import {
  computeStepBadgeLayout,
  StepBadgeOverlay,
} from "@/components/annotations/StepBadgeOverlay";
import { computeArrowGeometry, toPixelPoint, toPixelRect } from "../coords";
import {
  nearestEdgePoint,
  overlapArea,
  pointObstacle,
  resolveCalloutRect,
  resolveFloatingLabelRect,
  snapArrowTipToHighlightEdge,
} from "../layout";
import { tokenizeInlineAtoms, wrapVisualLines } from "../mathMarkdown";
import { getPalette } from "../palette";
import { sketchArrow, sketchBox, sketchCircle, sketchUnderline } from "../sketch";
import { AnnotationBatchSchema } from "@/schema/annotations";

describe("coordinate mapping", () => {
  it("maps 0..1000 normalized coordinates to viewport pixels accurately", () => {
    const vp = { width: 1440, height: 900 };
    expect(toPixelPoint({ x: 500, y: 250 }, vp)).toEqual({ x: 720, y: 225 });
    expect(toPixelPoint({ x: -10, y: 1200 }, vp)).toEqual({ x: 0, y: 900 });
    expect(toPixelRect({ x: 100, y: 200, w: 300, h: 400 }, vp)).toEqual({
      x: 144,
      y: 180,
      w: 432,
      h: 360,
    });
  });

  it("produces valid SVG paths for curved arrows", () => {
    const geom = computeArrowGeometry({ x: 100, y: 100 }, { x: 400, y: 300 }, 0.2);
    expect(geom.shaftPath).toMatch(/^M 100\.0 100\.0 Q /);
    expect(geom.headPath).toMatch(/^M 400\.0 300\.0 L .* Z$/);
    expect(geom.approxLength).toBeGreaterThan(300);
  });
});

describe("callout collision avoidance", () => {
  it("moves callout away from a highlighted PDF formula obstacle", () => {
    const viewport = { width: 1440, height: 900 };
    const obstacle = { x: 300, y: 300, w: 300, h: 120 };

    const placed = resolveCalloutRect({
      preferred: { x: 310, y: 310 },
      width: 360,
      estimatedHeight: 220,
      viewport,
      obstacles: [obstacle],
    });

    // Must remain inside viewport
    expect(placed.x).toBeGreaterThanOrEqual(20);
    expect(placed.y).toBeGreaterThanOrEqual(20);
    expect(placed.x + placed.w).toBeLessThanOrEqual(viewport.width - 20);
    expect(placed.y + placed.h).toBeLessThanOrEqual(viewport.height - 20);

    // Must not overlap obstacle
    const xOverlap = Math.max(
      0,
      Math.min(placed.x + placed.w, obstacle.x + obstacle.w) -
        Math.max(placed.x, obstacle.x)
    );
    const yOverlap = Math.max(
      0,
      Math.min(placed.y + placed.h, obstacle.y + obstacle.h) -
        Math.max(placed.y, obstacle.y)
    );
    expect(xOverlap * yOverlap).toBe(0);
  });

  it("finds nearest perimeter edge for anchor leader line", () => {
    const card = { x: 500, y: 200, w: 300, h: 200 };
    const edge = nearestEdgePoint(card, { x: 350, y: 280 });
    expect(edge).toEqual({ x: 500, y: 280 });
  });

  it("never overflows viewport and keeps callouts & labels off marked arrow targets", () => {
    const viewport = { width: 1512, height: 982 };
    const arrowTarget = pointObstacle({ x: 1380, y: 880 }, 65, 50);

    const card = resolveCalloutRect({
      preferred: { x: 1320, y: 820 },
      width: 440,
      estimatedHeight: 360,
      viewport,
      obstacles: [arrowTarget],
    });
    expect(card.x).toBeGreaterThanOrEqual(24);
    expect(card.y).toBeGreaterThanOrEqual(24);
    expect(card.x + card.w).toBeLessThanOrEqual(viewport.width - 24);
    expect(card.y + card.h).toBeLessThanOrEqual(viewport.height - 24);
    expect(overlapArea(card, arrowTarget)).toBe(0);

    const label = resolveFloatingLabelRect({
      preferredCenter: { x: 1380, y: 880 },
      width: 240,
      height: 56,
      viewport,
      targetObstacles: [arrowTarget],
      softObstacles: [card],
    });
    expect(label.x).toBeGreaterThanOrEqual(20);
    expect(label.x + label.w).toBeLessThanOrEqual(viewport.width - 20);
    expect(label.y + label.h).toBeLessThanOrEqual(viewport.height - 20);
    expect(overlapArea(label, arrowTarget)).toBe(0);
  });

  it("prevents floating label teleportation to distant targetObstacles and flanks nearby softObstacles", () => {
    const viewport = { width: 1920, height: 1080 };
    const preferredCenter = { x: 420, y: 520 };
    // Distant target obstacle ~950px away that previously attracted teleported labels
    const distantTarget = { x: 1350, y: 480, w: 120, h: 80 };
    // Nearby softObstacle (e.g. a callout card) overlapping preferredCenter
    const nearbyCallout = { x: 320, y: 460, w: 320, h: 160 };

    const placed = resolveFloatingLabelRect({
      preferredCenter,
      width: 220,
      height: 44,
      viewport,
      targetObstacles: [distantTarget],
      softObstacles: [nearbyCallout],
    });

    // Must not overlap nearbyCallout or distantTarget
    expect(overlapArea(placed, nearbyCallout)).toBe(0);
    expect(overlapArea(placed, distantTarget)).toBe(0);

    // Must stay tightly anchored near preferredCenter (<= 240px), never teleporting 930px away
    const placedCenter = {
      x: placed.x + placed.w / 2,
      y: placed.y + placed.h / 2,
    };
    const dist = Math.hypot(
      placedCenter.x - preferredCenter.x,
      placedCenter.y - preferredCenter.y
    );
    expect(dist).toBeLessThanOrEqual(240);
  });

  it("allows annotations in the top-center viewport area while respecting clean viewport margins", () => {
    const viewport = { width: 1440, height: 900 };

    const label = resolveFloatingLabelRect({
      preferredCenter: { x: 720, y: 64 },
      width: 240,
      height: 44,
      viewport,
      targetObstacles: [],
      softObstacles: [],
    });

    // Top-center is free (no legacy 172px prompt-bar dead zone), clamped to clean 20px margin
    expect(label.y).toBeGreaterThanOrEqual(20);
    expect(label.y).toBeLessThan(80);
    expect(label.x).toBeGreaterThanOrEqual(20);
    expect(label.x + label.w).toBeLessThanOrEqual(viewport.width - 20);

    const card = resolveCalloutRect({
      preferred: { x: 540, y: 36 },
      width: 360,
      estimatedHeight: 160,
      viewport,
      obstacles: [],
    });
    expect(card.y).toBe(36);
    expect(card.x).toBe(540);
  });
});

describe("annotation schema validation", () => {
  it("accepts a mixed batch with arrow and KaTeX callout and defaults dismiss_on_click", () => {
    const parsed = AnnotationBatchSchema.parse({
      op: "replace_all",
      annotations: [
        {
          kind: "arrow",
          id: "a1",
          from: { x: 100, y: 100 },
          to: { x: 350, y: 240 },
          label: "Click checkbox",
          color: "amber",
          dismiss_on_click: true,
          group: "step-1",
        },
        {
          kind: "callout",
          id: "c1",
          preferred_pos: { x: 520, y: 200 },
          title: "Formula",
          body_markdown: "$$e^{i\\pi} + 1 = 0$$",
          color: "violet",
        },
      ],
    });
    expect(parsed.annotations).toHaveLength(2);
    expect(parsed.annotations[0]?.dismiss_on_click).toBe(true);
    expect(parsed.annotations[0]?.group).toBe("step-1");
    expect(parsed.annotations[1]?.dismiss_on_click).toBe(false);
    expect(parsed.annotations[1]?.group).toBeUndefined();
  });
});

describe("lightboard sketch geometry", () => {
  it("generates deterministic organic marker paths for arrows, circles, boxes, and underlines", () => {
    const a1 = sketchArrow({ x: 100, y: 120 }, { x: 420, y: 310 }, 0.2, "arrow-1");
    const a2 = sketchArrow({ x: 100, y: 120 }, { x: 420, y: 310 }, 0.2, "arrow-1");
    expect(a1.shaftPath).toBe(a2.shaftPath);
    expect(a1.shaftSecondaryPath).toBe(a2.shaftSecondaryPath);
    expect(a1.shaftSecondaryPath).not.toBe(a1.shaftPath);
    expect(a1.wingLeftPath).toMatch(/^M 420\.0 310\.0 Q /);
    expect(a1.wingRightPath).toMatch(/^M 420\.0 310\.0 Q /);
    expect(a1.wingLeftSecondaryPath.startsWith("M ")).toBe(true);
    expect(a1.wingRightSecondaryPath.startsWith("M ")).toBe(true);

    const circle = sketchCircle({ x: 200, y: 200, w: 160, h: 70 }, "c-1");
    expect(circle.path).toBe(circle.primaryPath);
    expect(circle.primaryPath).toMatch(/^M .* C /);
    expect(circle.secondaryPath).toMatch(/^M .* C /);
    expect(circle.secondaryPath).not.toBe(circle.primaryPath);
    expect(circle.length).toBeGreaterThan(200);

    const box = sketchBox({ x: 100, y: 100, w: 120, h: 50 }, "b-1");
    expect(box.path).toBe(box.primaryPath);
    expect(box.primaryPath).toMatch(/^M .* C /);
    expect(box.secondaryPath).toMatch(/^M .* C /);
    expect(box.secondaryPath).not.toBe(box.primaryPath);

    const ul = sketchUnderline({ x: 100, y: 200, w: 180, h: 30 }, "u-1");
    expect(ul.primaryPath).toMatch(/^M .* C /);
    expect(ul.secondaryPath).toMatch(/^M .* C /);
  });
});

describe("mathMarkdown delimiter-safe line wrapping", () => {
  it("keeps every inline KaTeX pair intact when >=3 formulas appear in one sentence", () => {
    const sentence =
      "3. Für gleiches $n$ gilt $E_n \\propto 1/L^2$: Bei $L \\to L/2$ wird $E_n$ viermal so groß.";
    const lines = wrapVisualLines(sentence, 44);
    expect(lines.length).toBeGreaterThanOrEqual(2);

    // Every wrapped line must have an even count of `$` delimiters (zero split formulas!)
    for (const line of lines) {
      const dollarCount = (line.match(/\$/g) ?? []).length;
      expect(dollarCount % 2).toBe(0);
    }

    const joined = lines.join(" ");
    expect(joined).toContain("$n$");
    expect(joined).toContain("$E_n \\propto 1/L^2$:");
    expect(joined).toContain("$L \\to L/2$");
    expect(joined).toContain("$E_n$");
  });

  it("preserves parenthesized and punctuated inline math, bold, and code spans", () => {
    const text =
      "Konstanten ($e, \\varepsilon_0$) sowie Ihr $pK_s$-Wert **−6,30** und `es2022` bleiben ganz.";
    const atoms = tokenizeInlineAtoms(text);
    expect(atoms).toContain("($e, \\varepsilon_0$)");
    expect(atoms).toContain("$pK_s$-Wert");
    expect(atoms).toContain("**−6,30**");
    expect(atoms).toContain("`es2022`");

    const lines = wrapVisualLines(text, 36);
    for (const line of lines) {
      expect((line.match(/\$/g) ?? []).length % 2).toBe(0);
      expect((line.match(/\*\*/g) ?? []).length % 2).toBe(0);
      expect((line.match(/`/g) ?? []).length % 2).toBe(0);
    }
    // Regression check for S2: "Ihr" must not become a lone 1-word first line
    expect(lines[0]).not.toBe("Ihr");
  });
});

describe("arrow tip edge-snapping and adaptive surface palettes", () => {
  it("snaps arrow tip onto outer highlight edge and prefers the most specific nested cell", () => {
    const rowRect = { x: 707, y: 329, w: 571, h: 32 };
    const cellRect = { x: 1157, y: 333, w: 48, h: 23 }; // e.g. `-6,30` cell inside row
    const fromPx = { x: 1297, y: 403 };
    const toPx = { x: 1181, y: 345 }; // center of `-6,30` cell

    const snapped = snapArrowTipToHighlightEdge(fromPx, toPx, [
      rowRect,
      cellRect,
    ]);

    // Must snap to outer inflated edge of cellRect (pad = 7), NOT stay inside cellRect
    expect(snapped.x).toBeCloseTo(cellRect.x + cellRect.w + 7, 1);
    expect(snapped.y).toBeCloseTo(cellRect.y + cellRect.h + 7, 1);

    // Arrow aiming far away (>12px) remains untouched
    const farTo = { x: 300, y: 700 };
    expect(snapArrowTipToHighlightEdge(fromPx, farTo, [rowRect, cellRect])).toEqual(
      farTo
    );

    // Arrow aiming within 12px proximity of highlight still snaps cleanly
    const nearTo = { x: cellRect.x + cellRect.w + 8, y: cellRect.y + 10 };
    const snappedNear = snapArrowTipToHighlightEdge(fromPx, nearTo, [cellRect]);
    expect(snappedNear.x).toBeCloseTo(cellRect.x + cellRect.w + 7, 1);
  });

  it("provides adaptive dark neon and light paper-ink palettes", () => {
    const darkCyan = getPalette("cyan", "dark");
    const lightCyan = getPalette("cyan", "light");
    expect(darkCyan).toEqual(getPalette("cyan"));
    expect(lightCyan.neon).not.toBe(darkCyan.neon);
    expect(lightCyan.contrastHalo).toContain("255, 255, 255");
  });
});

describe("StepBadgeOverlay viewport safety", () => {
  it("clamps left-edge badge circle inside viewport without negative x and flips right-edge label left", () => {
    const viewport = { width: 1440, height: 900 };
    const leftHtml = renderToStaticMarkup(
      createElement(StepBadgeOverlay, {
        annotation: {
          kind: "step_badge",
          id: "sb-left",
          at: { x: 0, y: 500 },
          step: 1,
          label: "Links am Rand",
          color: "amber",
          dismiss_on_click: false,
        },
        viewport,
      })
    );
    // cx = clamp(0, 30, 1410) = 30 -> left = 30 - 22 = 8px (never negative, no -translate-x-1/2 on row)
    expect(leftHtml).toContain("left:8px");
    expect(leftHtml).toContain("left-[52px]");
    expect(leftHtml).not.toContain("-translate-x-1/2");

    const rightHtml = renderToStaticMarkup(
      createElement(StepBadgeOverlay, {
        annotation: {
          kind: "step_badge",
          id: "sb-right",
          at: { x: 990, y: 500 },
          step: 2,
          label: "Rechts am Rand",
          color: "cyan",
          dismiss_on_click: false,
        },
        viewport,
      })
    );
    // cx = clamp(1425.6, 30, 1410) = 1410 -> left = 1388px, label flips to left side via right-[52px]
    expect(rightHtml).toContain("left:1388px");
    expect(rightHtml).toContain("right-[52px]");
    // Outer wrapper must never hold sw-write or clip label inside h-11 w-11
    expect(leftHtml).toMatch(/^<div class="pointer-events-none absolute overflow-visible"/);
    expect(leftHtml).not.toContain("Click to dismiss");
    expect(leftHtml).not.toContain("Klicken zum Abhaken");

    // When global pass-through click dismiss is active (enableDirectClickFallback=false, default),
    // dismiss_on_click badges must stay completely pointer-events-none so clicks pass straight through.
    const passThroughDismissableHtml = renderToStaticMarkup(
      createElement(StepBadgeOverlay, {
        annotation: {
          kind: "step_badge",
          id: "sb-click-pass-through",
          at: { x: 300, y: 300 },
          step: 3,
          label: "Confirm",
          color: "emerald",
          dismiss_on_click: true,
        },
        viewport,
      })
    );
    expect(passThroughDismissableHtml).not.toContain("pointer-events-auto");
    expect(passThroughDismissableHtml).not.toContain("Click to dismiss");
    expect(passThroughDismissableHtml).not.toContain("Klicken zum Abhaken");
    expect(passThroughDismissableHtml).toContain("Confirm");

    // Only when enableDirectClickFallback=true AND dismiss_on_click=true is the circle directly clickable.
    const fallbackDismissableHtml = renderToStaticMarkup(
      createElement(StepBadgeOverlay, {
        annotation: {
          kind: "step_badge",
          id: "sb-click-fallback",
          at: { x: 300, y: 300 },
          step: 3,
          label: "Confirm",
          color: "emerald",
          dismiss_on_click: true,
        },
        viewport,
        enableDirectClickFallback: true,
      })
    );
    expect(fallbackDismissableHtml).toContain("pointer-events-auto cursor-pointer");
    expect(fallbackDismissableHtml).toContain('title="Click to dismiss"');
    expect(fallbackDismissableHtml).not.toContain("Klicken zum Abhaken");

    // Non-dismissable badges stay pointer-events-none even when direct-click fallback is enabled.
    const fallbackStaticHtml = renderToStaticMarkup(
      createElement(StepBadgeOverlay, {
        annotation: {
          kind: "step_badge",
          id: "sb-static-fallback",
          at: { x: 300, y: 300 },
          step: 4,
          label: "Read only",
          color: "amber",
          dismiss_on_click: false,
        },
        viewport,
        enableDirectClickFallback: true,
      })
    );
    expect(fallbackStaticHtml).not.toContain("pointer-events-auto");
    expect(fallbackStaticHtml).not.toContain("Click to dismiss");
  });

  it("computes step badge label rectangles accurately so floating labels avoid collisions", () => {
    const viewport = { width: 1280, height: 800 };
    const rightSideLayout = computeStepBadgeLayout(
      {
        kind: "step_badge",
        id: "sb-r",
        at: { x: 920, y: 400 },
        step: 1,
        label: "Click Save Settings",
        color: "amber",
        dismiss_on_click: false,
      },
      viewport
    );
    expect(rightSideLayout.placeLeft).toBe(true);
    expect(rightSideLayout.labelRect).not.toBeNull();
    expect(rightSideLayout.labelRect!.x + rightSideLayout.labelRect!.w).toBeLessThanOrEqual(
      rightSideLayout.cx - 30 + 1
    );

    const leftSideLayout = computeStepBadgeLayout(
      {
        kind: "step_badge",
        id: "sb-l",
        at: { x: 200, y: 400 },
        step: 2,
        label: "Open Preferences",
        color: "cyan",
        dismiss_on_click: false,
      },
      viewport
    );
    expect(leftSideLayout.placeLeft).toBe(false);
    expect(leftSideLayout.labelRect).not.toBeNull();
    expect(leftSideLayout.labelRect!.x).toBe(leftSideLayout.cx + 30);

    // Floating label preferring the exact center of the step badge label moves clear of it
    const badgeLabelRect = leftSideLayout.labelRect!;
    const placed = resolveFloatingLabelRect({
      preferredCenter: {
        x: badgeLabelRect.x + badgeLabelRect.w / 2,
        y: badgeLabelRect.y + badgeLabelRect.h / 2,
      },
      width: 180,
      height: 40,
      viewport,
      targetObstacles: [pointObstacle({ x: leftSideLayout.cx, y: leftSideLayout.cy }, 38, 38)],
      softObstacles: [badgeLabelRect],
    });
    expect(overlapArea(placed, badgeLabelRect)).toBe(0);
  });

  it("wraps long HighlightLabel text within 280px instead of overflowing with whitespace-nowrap", () => {
    const html = renderToStaticMarkup(
      createElement(HighlightLabel, {
        annotation: {
          kind: "highlight",
          id: "hl-long",
          rect: { x: 780, y: 200, w: 180, h: 60 },
          shape: "box",
          label: "Very long highlight annotation label that must wrap cleanly inside viewport",
          color: "coral",
          dismiss_on_click: false,
        },
        viewport: { width: 1280, height: 800 },
        labelRectOverride: { x: 980, y: 120, w: 280, h: 108 },
      })
    );
    expect(html).toContain("max-w-[280px]");
    expect(html).toContain("break-words");
    expect(html).toContain("leading-tight");
    expect(html).not.toContain("whitespace-nowrap");
  });
});
