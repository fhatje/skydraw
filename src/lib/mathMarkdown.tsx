import katex from "katex";
import React, { type CSSProperties } from "react";

import type { SurfaceTone } from "@/schema/annotations";
import type { MarkerPalette } from "./palette";

export type BlockSegment =
  | { type: "math_block"; content: string }
  | { type: "quote"; content: string }
  | {
      type: "line";
      content: string;
      newParagraph: boolean;
      listMarker?: string;
      listContinuation?: boolean;
    };

const LIST_ITEM_RE = /^([-*•]|\d+\.)\s+(.+)$/;

const KATEX_BASE_OPTIONS = {
  throwOnError: false,
  strict: "ignore" as const,
  trust: false,
  maxSize: 10,
  maxExpand: 200,
};

function findClosingDisplayMath(text: string, startAfterOpen: number): number {
  for (let i = startAfterOpen; i + 1 < text.length; i++) {
    const ch = text.charAt(i);
    if (ch === "\\" && i + 1 < text.length) {
      i++;
      continue;
    }
    if (ch === "$" && text.charAt(i + 1) === "$") {
      return i;
    }
  }
  return -1;
}

function pushProseBlocks(prose: string, blocks: BlockSegment[]): void {
  const rawParagraphs = prose
    .split(/\n{2,}/)
    .map((p) => p.trim())
    .filter(Boolean);

  for (const para of rawParagraphs) {
    if (para.startsWith("> ")) {
      blocks.push({
        type: "quote",
        content: para
          .split("\n")
          .map((line) => line.replace(/^>\s?/, ""))
          .join("\n"),
      });
    } else {
      // Split long prose into natural short visual lines (~44 chars) so each line
      // swiftly writes itself left-to-right like real handwriting!
      const rawLines = para
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean);
      let firstInPara = true;
      for (const rawLine of rawLines) {
        const listMatch = rawLine.match(LIST_ITEM_RE);
        if (listMatch && listMatch[1] && listMatch[2]) {
          const rawMarker = listMatch[1];
          const marker =
            rawMarker === "-" || rawMarker === "*" ? "•" : rawMarker;
          const body = listMatch[2].trim();
          const wrapped = wrapVisualLines(body, 40);
          wrapped.forEach((piece, lineIdx) => {
            blocks.push({
              type: "line",
              content: piece,
              newParagraph: firstInPara && lineIdx === 0,
              listMarker: lineIdx === 0 ? marker : undefined,
              listContinuation: lineIdx > 0,
            });
          });
          firstInPara = false;
        } else {
          const wrapped = wrapVisualLines(rawLine, 44);
          for (const piece of wrapped) {
            blocks.push({
              type: "line",
              content: piece,
              newParagraph: firstInPara,
            });
            firstInPara = false;
          }
        }
      }
    }
  }
}

export function parseBlocks(markdown: string): BlockSegment[] {
  const blocks: BlockSegment[] = [];
  const normalized = markdown.replace(/\r\n?/g, "\n");
  let proseBuf = "";
  let i = 0;

  while (i < normalized.length) {
    const ch = normalized.charAt(i);
    const nextCh = normalized.charAt(i + 1);

    // Keep backslash escapes intact so `\$\$` never opens display math
    if (ch === "\\" && i + 1 < normalized.length) {
      proseBuf += normalized.slice(i, i + 2);
      i += 2;
      continue;
    }

    // Keep inline code spans literal so `` `$$...$$` `` never opens display math
    if (ch === "`") {
      const closeTick = findClosingBacktick(normalized, i + 1);
      if (closeTick !== -1) {
        proseBuf += normalized.slice(i, closeTick + 1);
        i = closeTick + 1;
        continue;
      }
    }

    // Recognize unescaped display math `$$...$$` even after single newlines,
    // inline inside paragraphs, or on consecutive single-newline lines.
    if (ch === "$" && nextCh === "$") {
      const closeIdx = findClosingDisplayMath(normalized, i + 2);
      if (closeIdx !== -1) {
        const mathContent = normalized.slice(i + 2, closeIdx).trim();
        if (mathContent.length > 0) {
          if (proseBuf.trim().length > 0) {
            pushProseBlocks(proseBuf, blocks);
          }
          proseBuf = "";
          blocks.push({
            type: "math_block",
            content: mathContent,
          });
          i = closeIdx + 2;
          continue;
        }
        proseBuf += normalized.slice(i, closeIdx + 2);
        i = closeIdx + 2;
        continue;
      }
      proseBuf += "$$";
      i += 2;
      continue;
    }

    proseBuf += ch;
    i++;
  }

  if (proseBuf.trim().length > 0) {
    pushProseBlocks(proseBuf, blocks);
  }

  return blocks;
}

/**
 * Finds the closing `$` for an inline math span starting at `openIdx`.
 * Currency-safe rules:
 * - Opening `$` followed by whitespace or `$` does NOT start math.
 * - Escaped `\$` inside math is skipped.
 * - Closing `$` preceded by whitespace, followed by a digit `[0-9]`, or followed by `$`
 *   does NOT close math (keeping `$19 oder $29` literal while `$3x + 5 = 20$`,
 *   `$5\text{ m}$`, `($e, \varepsilon_0$)`, `$E_n$:`, `$pK_s$-Wert` render as KaTeX).
 */
function findClosingInlineDollar(text: string, openIdx: number): number {
  const startAfterOpen = openIdx + 1;
  if (startAfterOpen >= text.length) return -1;
  const firstCh = text.charAt(startAfterOpen);
  if (firstCh === "$" || /\s/.test(firstCh)) return -1;

  for (let i = startAfterOpen; i < text.length; i++) {
    const ch = text.charAt(i);
    if (ch === "\n") return -1;
    if (ch === "\\" && i + 1 < text.length) {
      i++;
      continue;
    }
    if (ch === "$") {
      if (i <= startAfterOpen) return -1;
      const prevCh = text.charAt(i - 1);
      const nextCh = i + 1 < text.length ? text.charAt(i + 1) : "";
      if (/\s/.test(prevCh) || /[0-9]/.test(nextCh) || nextCh === "$") {
        return -1;
      }
      return i;
    }
  }
  return -1;
}

function findClosingDoubleAsterisk(text: string, startAfterOpen: number): number {
  for (let i = startAfterOpen; i + 1 < text.length; i++) {
    const ch = text.charAt(i);
    if (ch === "\n") return -1;
    if (ch === "\\" && i + 1 < text.length) {
      i++;
      continue;
    }
    if (ch === "`") {
      const closeTick = findClosingBacktick(text, i + 1);
      if (closeTick !== -1) {
        i = closeTick;
        continue;
      }
    }
    if (ch === "$") {
      const closeDollar = findClosingInlineDollar(text, i);
      if (closeDollar !== -1) {
        i = closeDollar;
        continue;
      }
    }
    if (ch === "*" && text.charAt(i + 1) === "*") {
      return i > startAfterOpen ? i : -1;
    }
  }
  return -1;
}

function findClosingBacktick(text: string, startAfterOpen: number): number {
  for (let i = startAfterOpen; i < text.length; i++) {
    if (text.charAt(i) === "\n") return -1;
    if (text.charAt(i) === "`") {
      return i > startAfterOpen ? i : -1;
    }
  }
  return -1;
}

/**
 * Delimiter-safe scanner that splits text into whitespace-delimited atoms without EVER
 * splitting inside inline `$...$`, `**...**`, or `` `...` `` spans and without backtracking
 * across separate delimiters. Directly adjacent punctuation (e.g. `($e, \varepsilon_0$)`,
 * `$E_n$:`, `$pK_s$-Wert`) stays glued to its delimited span.
 */
export function tokenizeInlineAtoms(text: string): string[] {
  const atoms: string[] = [];
  let i = 0;
  const len = text.length;

  while (i < len) {
    while (i < len && /\s/.test(text.charAt(i))) i++;
    if (i >= len) break;

    let atom = "";
    while (i < len && !/\s/.test(text.charAt(i))) {
      const ch = text.charAt(i);
      const nextCh = text.charAt(i + 1);
      if (ch === "\\" && (nextCh === "$" || nextCh === "\\")) {
        atom += text.slice(i, i + 2);
        i += 2;
        continue;
      }
      if (ch === "`") {
        const closeIdx = findClosingBacktick(text, i + 1);
        if (closeIdx !== -1) {
          atom += text.slice(i, closeIdx + 1);
          i = closeIdx + 1;
          continue;
        }
      } else if (ch === "$" && nextCh !== "$") {
        const closeIdx = findClosingInlineDollar(text, i);
        if (closeIdx !== -1) {
          atom += text.slice(i, closeIdx + 1);
          i = closeIdx + 1;
          continue;
        }
      } else if (ch === "*" && nextCh === "*") {
        const closeIdx = findClosingDoubleAsterisk(text, i + 2);
        if (closeIdx !== -1) {
          atom += text.slice(i, closeIdx + 2);
          i = closeIdx + 2;
          continue;
        }
      }

      atom += ch;
      i++;
    }

    if (atom) atoms.push(atom);
  }

  return atoms;
}

/** Estimates rendered visual character width so LaTeX macros don't cause premature line breaks. */
function visualAtomLength(atom: string): number {
  let approx = atom
    .replace(/\$([^$\n]+)\$/g, (_, tex: string) =>
      tex
        .replace(/\\[a-zA-Z]+/g, "XX")
        .replace(/[{}_^]/g, "")
    )
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1");
  approx = approx.replace(/\s+/g, " ");
  return Math.max(1, approx.length);
}

function visualLineLength(atoms: string[]): number {
  if (atoms.length === 0) return 0;
  let total = atoms.length - 1;
  for (const atom of atoms) {
    total += visualAtomLength(atom);
  }
  return total;
}

/** Wraps text into visual lines without ever splitting inside inline `$...$`, `**...**`, or `` `...` `` (even with surrounding punctuation like `($e, \varepsilon_0$)`). */
export function wrapVisualLines(text: string, maxChars = 44): string[] {
  const atoms = tokenizeInlineAtoms(text);
  if (atoms.length === 0) return [text];
  if (visualLineLength(atoms) <= maxChars) return [atoms.join(" ")];

  const lines: string[][] = [];
  let current: string[] = [];
  let currentLen = 0;

  for (const atom of atoms) {
    const atomLen = visualAtomLength(atom);
    if (current.length === 0) {
      current = [atom];
      currentLen = atomLen;
    } else if (currentLen + 1 + atomLen <= maxChars) {
      current.push(atom);
      currentLen += 1 + atomLen;
    } else {
      lines.push(current);
      current = [atom];
      currentLen = atomLen;
    }
  }
  if (current.length > 0) lines.push(current);

  // Avoid ugly 1-word orphan last lines by absorbing tiny endings or balancing with the previous line
  if (lines.length >= 2) {
    const last = lines[lines.length - 1];
    const prev = lines[lines.length - 2];
    const lastWord = last?.[0];
    if (last && prev && last.length === 1 && lastWord && visualAtomLength(lastWord) <= 14) {
      const mergedLen = visualLineLength(prev) + 1 + visualAtomLength(lastWord);
      if (mergedLen <= maxChars + 6) {
        prev.push(lastWord);
        lines.pop();
      } else if (prev.length >= 3) {
        const moved = prev[prev.length - 1];
        if (moved) {
          const nextLastLen = visualAtomLength(moved) + 1 + visualAtomLength(lastWord);
          if (nextLastLen <= maxChars + 4) {
            prev.pop();
            last.unshift(moved);
          }
        }
      }
    }
  }

  return lines.map((line) => line.join(" "));
}

export function renderInline(
  text: string,
  palette?: MarkerPalette,
  depth = 0
): React.ReactNode[] {
  const tokens: React.ReactNode[] = [];
  let plainBuf = "";
  let key = 0;
  let i = 0;

  const flushPlain = () => {
    if (plainBuf.length > 0) {
      tokens.push(plainBuf);
      plainBuf = "";
    }
  };

  while (i < text.length) {
    const ch = text.charAt(i);
    const nextCh = text.charAt(i + 1);

    // Escaped dollar `\$` renders as literal `$` and never starts math
    if (ch === "\\" && nextCh === "$") {
      plainBuf += "$";
      i += 2;
      continue;
    }

    // Inline code stays strictly literal (no KaTeX inside backticks)
    if (ch === "`") {
      const closeIdx = findClosingBacktick(text, i + 1);
      if (closeIdx !== -1) {
        flushPlain();
        tokens.push(
          <code
            key={key++}
            className="font-mono text-[0.78em] font-semibold"
            style={
              palette
                ? {
                    color: palette.core,
                    textShadow: palette.textShadow,
                  }
                : undefined
            }
          >
            {text.slice(i + 1, closeIdx)}
          </code>
        );
        i = closeIdx + 1;
        continue;
      }
    }

    // Currency-safe inline math `$...$`
    if (ch === "$") {
      const closeIdx = findClosingInlineDollar(text, i);
      if (closeIdx !== -1) {
        flushPlain();
        const tex = text.slice(i + 1, closeIdx);
        const html = katex.renderToString(tex, {
          ...KATEX_BASE_OPTIONS,
          displayMode: false,
        });
        tokens.push(
          <span
            key={key++}
            className="inline-block align-baseline"
            style={
              palette
                ? {
                    color: palette.core,
                    textShadow: palette.textShadow,
                  }
                : undefined
            }
            dangerouslySetInnerHTML={{ __html: html }}
          />
        );
        i = closeIdx + 1;
        continue;
      }
    }

    // Bold `**...**` with recursive inline rendering (supports inline KaTeX & code inside bold)
    if (ch === "*" && nextCh === "*" && depth < 4) {
      const closeIdx = findClosingDoubleAsterisk(text, i + 2);
      if (closeIdx !== -1) {
        flushPlain();
        const inner = text.slice(i + 2, closeIdx);
        tokens.push(
          <strong
            key={key++}
            className="font-bold"
            style={
              palette
                ? {
                    color: palette.core,
                    textShadow: palette.textShadow,
                  }
                : undefined
            }
          >
            {renderInline(inner, palette, depth + 1)}
          </strong>
        );
        i = closeIdx + 2;
        continue;
      }
    }

    plainBuf += ch;
    i++;
  }

  flushPlain();
  return tokens;
}

export function MathMarkdown({
  content,
  palette,
  surfaceTone = "dark",
  baseDelayMs = 0,
  animate = true,
}: {
  content: string;
  palette?: MarkerPalette;
  surfaceTone?: SurfaceTone;
  baseDelayMs?: number;
  animate?: boolean;
}) {
  const blocks = parseBlocks(content);
  const backdropClass =
    surfaceTone === "light"
      ? "sw-letter-backdrop-light"
      : "sw-letter-backdrop";
  let cursorMs = baseDelayMs;

  return (
    <div
      className="sw-marker-hand sw-lightboard-math overflow-visible text-[24px] leading-[1.28]"
      style={
        palette
          ? ({
              color: palette.ink,
              textShadow: palette.textShadow,
              "--sw-math-box-glow": palette.mathBoxGlow,
              "--sw-math-svg-glow": palette.mathSvgGlow,
            } as CSSProperties)
          : undefined
      }
    >
      {blocks.map((block, idx) => {
        const durMs =
          block.type === "math_block"
            ? 280
            : Math.min(280, Math.max(170, block.content.length * 6));
        const lineDelay = cursorMs;
        cursorMs += Math.round(durMs * 0.34);

        const animClass = animate ? "sw-handwrite" : "";
        const animStyle = animate
          ? ({
              "--sw-delay": `${lineDelay}ms`,
              "--sw-write-dur": `${durMs}ms`,
            } as CSSProperties)
          : undefined;

        if (block.type === "math_block") {
          const html = katex.renderToString(block.content, {
            ...KATEX_BASE_OPTIONS,
            displayMode: true,
          });
          return (
            <div
              key={idx}
              className={`${animClass} ${backdropClass} -mx-4 -my-2 overflow-visible px-4 py-3`}
              style={{
                ...animStyle,
                ...(palette
                  ? {
                      color: palette.core,
                      textShadow: palette.textShadow,
                    }
                  : {}),
              }}
              dangerouslySetInnerHTML={{ __html: html }}
            />
          );
        }
        if (block.type === "quote") {
          return (
            <blockquote
              key={idx}
              className={`${animClass} ${backdropClass} relative mt-2 overflow-visible pl-4 italic break-words [overflow-wrap:anywhere]`}
              style={animStyle}
            >
              <span
                aria-hidden
                className="pointer-events-none absolute top-1 bottom-1 left-0 w-[3px] rounded-full"
                style={
                  palette
                    ? {
                        backgroundColor:
                          surfaceTone === "light" ? palette.neon : palette.core,
                        boxShadow: palette.mathBoxGlow,
                      }
                    : undefined
                }
              />
              {renderInline(block.content, palette)}
            </blockquote>
          );
        }
        if (block.listMarker || block.listContinuation) {
          return (
            <div
              key={idx}
              className={`${animClass} ${backdropClass} flex items-baseline gap-2 overflow-visible ${
                block.newParagraph && idx > 0
                  ? "mt-2"
                  : block.listMarker
                    ? "mt-1"
                    : "mt-0.5"
              }`}
              style={animStyle}
            >
              <span
                className="inline-block w-6 shrink-0 text-right"
                style={
                  palette
                    ? {
                        color: palette.core,
                        textShadow: palette.textShadow,
                      }
                    : undefined
                }
                aria-hidden={block.listContinuation ? true : undefined}
              >
                {block.listMarker ?? ""}
              </span>
              <span className="min-w-0 flex-1 break-words [overflow-wrap:anywhere]">
                {renderInline(block.content, palette)}
              </span>
            </div>
          );
        }
        return (
          <div
            key={idx}
            className={`${animClass} ${backdropClass} overflow-visible break-words [overflow-wrap:anywhere] ${
              block.newParagraph && idx > 0 ? "mt-2" : "mt-0.5"
            }`}
            style={animStyle}
          >
            {renderInline(block.content, palette)}
          </div>
        );
      })}
    </div>
  );
}
