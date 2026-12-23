import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import {
  MathMarkdown,
  parseBlocks,
  tokenizeInlineAtoms,
  wrapVisualLines,
} from "../mathMarkdown";

function renderMath(content: string): string {
  return renderToStaticMarkup(
    createElement(MathMarkdown, { content, animate: false })
  );
}

describe("MathMarkdown block parsing", () => {
  it("recognizes display math separated by single newlines", () => {
    const blocks = parseBlocks("Text:\n$$E=mc^2$$\nWeiter");
    expect(blocks).toEqual([
      { type: "line", content: "Text:", newParagraph: true },
      { type: "math_block", content: "E=mc^2" },
      { type: "line", content: "Weiter", newParagraph: true },
    ]);
  });

  it("splits consecutive single-newline display math blocks into separate math_blocks", () => {
    const blocks = parseBlocks("$$a=1$$\n$$b=2$$");
    expect(blocks).toEqual([
      { type: "math_block", content: "a=1" },
      { type: "math_block", content: "b=2" },
    ]);
  });

  it("recognizes inline display math inside a paragraph and skips escaped \\$\\$", () => {
    const input = "Hier gilt $$E=mc^2$$ sofort und \\$\\$ bleibt Text.";
    const blocks = parseBlocks(input);
    expect(blocks[0]).toMatchObject({ type: "line", content: "Hier gilt" });
    expect(blocks[1]).toEqual({ type: "math_block", content: "E=mc^2" });
    expect(blocks[2]).toMatchObject({
      type: "line",
      content: "sofort und \\$\\$ bleibt Text.",
    });

    const html = renderMath(input);
    expect(html).toContain("katex-display");
    expect(html).toContain("sofort und $$ bleibt Text.");
    expect(html).not.toContain("katex-error");
  });

  it("wraps display math containers safely and applies overflow-wrap to long URLs", () => {
    const longUrl = "https://example.com/" + "segment-".repeat(25);
    const html = renderMath(
      `${longUrl}\n$$\\sum_{k=1}^{\\infty} \\frac{1}{k^2} = \\frac{\\pi^2}{6}$$`
    );
    expect(html).toContain("overflow-x-auto");
    expect(html).toContain("max-w-full");
    expect(html).toContain("break-words");
    expect(html).toContain("[overflow-wrap:anywhere]");
  });
});

describe("MathMarkdown inline parsing, currency safety & recursion", () => {
  it("renders recursive KaTeX inside bold **...** spans", () => {
    const html = renderMath("**Wichtig: $E = mc^2$**");
    expect(html).toContain("<strong");
    expect(html).toContain("Wichtig: ");
    expect(html).toContain("katex");
    expect(html).not.toContain("$E = mc^2$");
    expect(html).not.toContain("katex-error");
  });

  it("keeps escaped \\$ and currency $19 oder $29 literal while rendering real inline KaTeX", () => {
    const prose =
      "Kosten: \\$5, $19 oder $29 (sowie $10-$20), aber $3x + 5 = 20$ und $5\\text{ m}$.";
    const atoms = tokenizeInlineAtoms(prose);
    // Currency spans must not merge across words as a single math atom
    expect(atoms).toContain("$19");
    expect(atoms).toContain("oder");
    expect(atoms).toContain("$29");
    expect(atoms).toContain("$3x + 5 = 20$");
    expect(atoms).toContain("$5\\text{ m}$.");

    const html = renderMath(prose);
    expect(html).toContain("Kosten: $5, $19 oder $29 (sowie $10-$20),");
    expect((html.match(/class="katex"/g) ?? []).length).toBe(2);
    expect(html).not.toContain("$3x + 5 = 20$");
    expect(html).not.toContain("$5\\text{ m}$");
    expect(html).not.toContain("katex-error");
  });

  it("keeps inline code literal with no KaTeX rendering inside backticks", () => {
    const html = renderMath(
      "Code `$E = mc^2$` und **fett `$$x$$`** bleiben roh."
    );
    expect(html).toContain("<code");
    expect(html).toContain("$E = mc^2$");
    expect(html).toContain("$$x$$");
    expect(html).not.toContain("katex");
  });

  it("renders multi-inline KaTeX with punctuation like ($e, \\varepsilon_0$), $E_n$:, and $pK_s$-Wert", () => {
    const text =
      "Konstanten ($e, \\varepsilon_0$), $E_n$: und $pK_s$-Wert bei $L \\to L/2$.";
    const lines = wrapVisualLines(text, 44);
    for (const line of lines) {
      expect((line.match(/\$/g) ?? []).length % 2).toBe(0);
    }

    const html = renderMath(text);
    const katexCount = (html.match(/class="katex"/g) ?? []).length;
    expect(katexCount).toBe(4);
    expect(html).toContain("-Wert");
    expect(html).not.toContain("katex-error");
  });
});
