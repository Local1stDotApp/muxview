// Draws a conversation's rows. Nothing is cut: a long output is shown in a
// box that opens to its full length, and a folded run opens on a tap.

import type { Block, Item, Run, Step } from "./api";
import { clock, h } from "./dom";
import { t, tn } from "./l10n";

/** Rows the person opened, by index, so a redraw keeps them open. */
export interface Openings {
  runs: Set<number>;
  outputs: Set<string>;
}

const OUTPUT_LINES = 14;

/** Whether an output shows folded to its first lines until it is opened. */
export function isLongOutput(text: string): boolean {
  return text.split("\n").length > OUTPUT_LINES;
}

export function renderItem(item: Item, index: number, open: Openings, redraw: (index: number) => void): HTMLElement {
  switch (item.t) {
    case "user":
      return h("div", { class: "row user" }, h("div", { class: "bubble", dir: "auto" }, item.text));
    case "assistant":
      return h(
        "div",
        { class: "row assistant", dir: "auto" },
        renderBlocks(item.blocks),
        item.at || item.model
          ? h("div", { class: "meta" }, [item.at ? clock(item.at) : null, item.model ?? null].filter(Boolean).join(" · "))
          : null,
      );
    case "thinking":
      // The terminal prints a thought whole, so it is not folded here either.
      return h("div", { class: "row thinking" }, h("div", { class: "label" }, t("agent_web_thinking")), h("div", { class: "text", dir: "auto" }, item.text));
    case "note":
      return h("div", { class: "row note", dir: "auto" }, item.mark ? h("span", { class: "mark" }, item.mark + " ") : null, item.text);
    case "turn":
      return h("div", { class: "row turn" }, `✻ ${item.text}` + (item.at ? ` · ${clock(item.at)}` : ""));
    case "compacted": {
      const isOpen = open.runs.has(index);
      const toggle = h(
        "button",
        {
          class: "fold",
          "aria-expanded": String(isOpen),
          onclick: () => {
            if (isOpen) open.runs.delete(index);
            else open.runs.add(index);
            redraw(index);
          },
        },
        h("span", { class: "chevron" }, isOpen ? "▾" : "▸"),
        t(item.automatic ? "agent_transcript_compacted_auto" : "agent_transcript_compacted"),
      );
      return h("div", { class: "row compacted" }, toggle, isOpen && item.text ? h("div", { class: "summary", dir: "auto" }, item.text) : null);
    }
    case "tools":
      return renderRun(item, index, open, redraw);
  }
}

function renderRun(item: Extract<Item, { t: "tools" }>, index: number, open: Openings, redraw: (index: number) => void): HTMLElement {
  const isOpen = open.runs.has(index);
  const toggle = h(
    "button",
    {
      class: "fold",
      "aria-expanded": String(isOpen),
      onclick: () => {
        if (isOpen) open.runs.delete(index);
        else open.runs.add(index);
        redraw(index);
      },
    },
    h("span", { class: "chevron" }, isOpen ? "▾" : "▸"),
    h("span", { class: "summary-text" }, item.summary),
    item.failed > 0 ? h("span", { class: "bad" }, tn("agent_web_failed_count", item.failed)) : null,
  );
  const row = h("div", { class: "row tools" + (item.failed > 0 ? " has-failure" : "") }, toggle);
  if (isOpen) row.appendChild(h("div", { class: "steps" }, item.steps.map((step, i) => renderStep(step, `${index}:${i}`, open, () => redraw(index)))));
  return row;
}

function renderStep(step: Step, key: string, open: Openings, redraw: () => void): HTMLElement {
  if (step.t === "call") {
    return h("div", { class: "call" }, h("span", { class: "name" }, step.name), step.text ? h("code", null, step.text) : null);
  }
  const lines = step.text.split("\n").length;
  const long = lines > OUTPUT_LINES;
  const isOpen = open.outputs.has(key);
  const output = h("pre", { class: "result" + (step.failed ? " failed" : "") + (long && !isOpen ? " clamped" : "") }, step.text || t("agent_web_no_output"));
  if (!long) return output;
  const toggle = h(
    "button",
    {
      class: "more",
      onclick: () => {
        if (isOpen) open.outputs.delete(key);
        else open.outputs.add(key);
        redraw();
      },
    },
    isOpen ? t("agent_web_show_less") : tn("agent_web_show_all_lines", lines),
  );
  return h("div", { class: "output" }, output, toggle);
}

export function renderBlocks(blocks: Block[]): DocumentFragment {
  const fragment = document.createDocumentFragment();
  for (const block of blocks) fragment.appendChild(renderBlock(block));
  return fragment;
}

function renderBlock(block: Block): HTMLElement {
  switch (block.b) {
    case "h": {
      const level = Math.min(Math.max(block.level, 1), 6);
      return h(`h${level}` as "h1", null, renderRuns(block.runs));
    }
    case "p":
      return h("p", null, renderRuns(block.runs));
    case "li": {
      const item = h(
        "div",
        { class: "li" },
        h("span", { class: "marker" }, block.checked === undefined ? (block.marker ?? "•") : block.checked ? "☑" : "☐"),
        h("span", null, renderRuns(block.runs)),
      );
      // Through the style object: the page's policy refuses style attributes.
      item.style.setProperty("--depth", String(block.depth));
      return item;
    }
    case "code":
      return h("pre", { class: "code" }, h("code", block.lang ? { "data-lang": block.lang } : null, block.text));
    case "quote":
      return h("blockquote", null, renderRuns(block.runs));
    case "hr":
      return h("hr");
    case "table":
      return h(
        "div",
        { class: "table" },
        h(
          "table",
          null,
          h("thead", null, h("tr", null, block.header.map((cell) => h("th", null, renderRuns(cell))))),
          h("tbody", null, block.rows.map((row) => h("tr", null, row.map((cell) => h("td", null, renderRuns(cell)))))),
        ),
      );
  }
}

function renderRuns(runs: Run[]): Node[] {
  return runs.map((run) => {
    let node: Node = document.createTextNode(run.text);
    if (run.c) node = h("code", null, node);
    if (run.e) node = h("em", null, node);
    if (run.s) node = h("strong", null, node);
    if (run.x) node = h("s", null, node);
    // The server keeps only web and mail links.
    if (run.href) node = h("a", { href: run.href, target: "_blank", rel: "noopener noreferrer" }, node);
    return node;
  });
}
