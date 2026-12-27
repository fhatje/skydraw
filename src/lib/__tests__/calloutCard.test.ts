import { isValidElement, type ReactElement, type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("react", async (importOriginal) => {
  const actual = await importOriginal<typeof import("react")>();
  return {
    ...actual,
    useId: () => ":callout-test:",
    useState: <T,>(initial: T | (() => T)) => [
      typeof initial === "function" ? (initial as () => T)() : initial,
      vi.fn(),
    ],
  };
});

import { CalloutCard } from "@/components/annotations/CalloutCard";
import type { CalloutAnnotation } from "@/schema/annotations";

type ElementProps = Record<string, unknown> & { children?: ReactNode };
type AnyReactElement = ReactElement<ElementProps>;

interface SyntheticEventStub {
  propagationStopped: boolean;
  defaultPrevented: boolean;
  stopPropagation: ReturnType<typeof vi.fn>;
  preventDefault: ReturnType<typeof vi.fn>;
}

function createEventStub(): SyntheticEventStub {
  const stub: SyntheticEventStub = {
    propagationStopped: false,
    defaultPrevented: false,
    stopPropagation: vi.fn(() => {
      stub.propagationStopped = true;
    }),
    preventDefault: vi.fn(() => {
      stub.defaultPrevented = true;
    }),
  };
  return stub;
}

/**
 * Finds the ancestor path `[root, ..., matched]` for the first element matching `predicate`.
 */
function findElementPath(
  node: ReactNode,
  predicate: (el: AnyReactElement) => boolean,
  ancestors: AnyReactElement[] = []
): AnyReactElement[] | null {
  if (Array.isArray(node)) {
    for (const child of node) {
      const found = findElementPath(child, predicate, ancestors);
      if (found) return found;
    }
    return null;
  }
  if (!isValidElement<ElementProps>(node)) return null;

  const path = [...ancestors, node];
  if (predicate(node)) return path;

  return findElementPath(node.props.children, predicate, path);
}

/**
 * Simulates DOM bubbling for a React event handler from target up to the root `<article>`.
 */
function dispatchBubblingEvent(
  path: AnyReactElement[],
  handlerProp: "onPointerDown" | "onClick",
  event = createEventStub()
): SyntheticEventStub {
  for (let i = path.length - 1; i >= 0; i -= 1) {
    const handler = path[i]?.props[handlerProp];
    if (typeof handler === "function") {
      (handler as (e: SyntheticEventStub) => void)(event);
    }
    if (event.propagationStopped) break;
  }
  return event;
}

const SAMPLE_ANNOTATION: CalloutAnnotation = {
  id: "callout-qa-1",
  kind: "callout",
  title: "Quadratic Formula",
  body_markdown: "Solve $ax^2 + bx + c = 0$ via $$x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$$",
  preferred_pos: { x: 620, y: 260 },
  color: "cyan",
  width_px: 410,
  dismiss_on_click: false,
};

function renderCalloutTree(overrides?: {
  onDismiss?: ReturnType<typeof vi.fn>;
  onPointerDown?: ReturnType<typeof vi.fn>;
}) {
  const onDismiss = overrides?.onDismiss ?? vi.fn();
  const onPointerDown = overrides?.onPointerDown ?? vi.fn();
  const registerEl = vi.fn();

  const tree = CalloutCard({
    annotation: SAMPLE_ANNOTATION,
    cardRect: { x: 800, y: 200, w: 410, h: 180 },
    onDismiss,
    onPointerDown,
    registerEl,
    surfaceTone: "dark",
  }) as AnyReactElement;

  return { tree, onDismiss, onPointerDown };
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("CalloutCard pointer, drag, and button interactions", () => {
  it("binds onPointerDown on <article> so dragging the title starts a drag", () => {
    const { tree, onPointerDown } = renderCalloutTree();

    expect(tree.type).toBe("article");
    expect(tree.props.onPointerDown).toBe(onPointerDown);

    const titlePath = findElementPath(tree, (el) => el.type === "h3");
    expect(titlePath).not.toBeNull();

    const event = dispatchBubblingEvent(titlePath!, "onPointerDown");
    expect(onPointerDown).toHaveBeenCalledTimes(1);
    expect(onPointerDown).toHaveBeenCalledWith(event);
  });

  it("lets pointerdown on the grip handle bubble through the controls container to <article>", () => {
    const { tree, onPointerDown } = renderCalloutTree();

    const gripPath = findElementPath(
      tree,
      (el) => el.type === "span" && el.props["aria-label"] === "Drag note"
    );
    expect(gripPath).not.toBeNull();

    const gripEl = gripPath![gripPath!.length - 1]!;
    const controlsContainer = gripPath![gripPath!.length - 2]!;

    expect(controlsContainer.type).toBe("div");
    expect(controlsContainer.props.onPointerDown).toBeUndefined();
    expect(gripEl.props.onPointerDown).toBeUndefined();
    expect(String(gripEl.props.className)).toContain("cursor-grab");
    expect(String(gripEl.props.className)).toContain("active:cursor-grabbing");

    const event = dispatchBubblingEvent(gripPath!, "onPointerDown");
    expect(event.propagationStopped).toBe(false);
    expect(onPointerDown).toHaveBeenCalledTimes(1);
    expect(onPointerDown).toHaveBeenCalledWith(event);
  });

  it("stops pointerdown propagation on both action buttons without calling preventDefault", () => {
    const { tree, onPointerDown } = renderCalloutTree();

    const copyPath = findElementPath(
      tree,
      (el) =>
        el.type === "button" && el.props.title === "Copy Markdown / LaTeX"
    );
    const dismissPath = findElementPath(
      tree,
      (el) => el.type === "button" && el.props.title === "Dismiss note"
    );
    expect(copyPath).not.toBeNull();
    expect(dismissPath).not.toBeNull();

    const copyPointerEvent = dispatchBubblingEvent(copyPath!, "onPointerDown");
    expect(copyPointerEvent.propagationStopped).toBe(true);
    expect(copyPointerEvent.defaultPrevented).toBe(false);

    const dismissPointerEvent = dispatchBubblingEvent(
      dismissPath!,
      "onPointerDown"
    );
    expect(dismissPointerEvent.propagationStopped).toBe(true);
    expect(dismissPointerEvent.defaultPrevented).toBe(false);

    expect(onPointerDown).not.toHaveBeenCalled();
  });

  it("stops propagation and invokes onDismiss(annotation.id) when clicking Dismiss note", () => {
    const { tree, onDismiss } = renderCalloutTree();

    const dismissPath = findElementPath(
      tree,
      (el) => el.type === "button" && el.props.title === "Dismiss note"
    );
    expect(dismissPath).not.toBeNull();

    const clickEvent = dispatchBubblingEvent(dismissPath!, "onClick");
    expect(clickEvent.propagationStopped).toBe(true);
    expect(onDismiss).toHaveBeenCalledTimes(1);
    expect(onDismiss).toHaveBeenCalledWith(SAMPLE_ANNOTATION.id);
  });

  it("stops propagation and copies body_markdown when clicking Copy Markdown / LaTeX", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    vi.stubGlobal("window", { setTimeout: vi.fn() });

    const { tree } = renderCalloutTree();

    const copyPath = findElementPath(
      tree,
      (el) =>
        el.type === "button" && el.props.title === "Copy Markdown / LaTeX"
    );
    expect(copyPath).not.toBeNull();

    const clickEvent = dispatchBubblingEvent(copyPath!, "onClick");
    expect(clickEvent.propagationStopped).toBe(true);
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(writeText).toHaveBeenCalledWith(SAMPLE_ANNOTATION.body_markdown);
  });
});
