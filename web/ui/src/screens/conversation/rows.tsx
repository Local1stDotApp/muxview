// A conversation's rows. Nothing is cut: a long output shows folded to its
// first lines with a way to open it whole, and a folded run opens on a tap.

import { memo, useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import type { Block, Item, Run, Step } from "../../core/api";
import { copyText } from "../../core/copy";
import { t, tn } from "../../core/l10n";
import { clock } from "../../core/time";
import { CheckIcon, ChevronIcon, CopyIcon } from "../../ui/icons";
import { isLongOutput } from "./controller";
import { MarkedLine } from "./marked";

/** One row of the log. [opened] names what the reader opened in it: "r" for the row, "o<step>" for an output. */
export const Row = memo(function Row({ item, rowKey, opened, toggle }: { item: Item; rowKey: number; opened: string; toggle: (id: string) => void }) {
  switch (item.t) {
    case "user":
      return (
        <div className="row user">
          <div className="bubble" dir="auto">
            {item.text}
          </div>
        </div>
      );
    case "assistant":
      return (
        <div className="row assistant" dir="auto">
          <Blocks blocks={item.blocks} />
          {item.at || item.model ? <div className="meta">{[item.at ? clock(item.at) : null, item.model ?? null].filter(Boolean).join(" · ")}</div> : null}
        </div>
      );
    case "thinking":
      // The terminal prints a thought whole, so it is not folded here either.
      return (
        <div className="row thinking">
          <div className="label">{t("agent_web_thinking")}</div>
          <div className="thinking-text" dir="auto">
            {item.text}
          </div>
        </div>
      );
    case "note": {
      // Several lines (a command's output, a hook's error) keep the terminal's columns.
      const className = item.text.includes("\n") ? "row note several" : "row note";
      return item.mark ? (
        <MarkedLine className={className} mark={item.mark} dir="auto">
          {item.text}
        </MarkedLine>
      ) : (
        <div className={className} dir="auto">
          {item.text}
        </div>
      );
    }
    case "turn":
      return (
        <div className="row turn">
          <span className="mark">✻ </span>
          {item.text}
          {item.at ? <span className="meta"> · {clock(item.at)}</span> : null}
        </div>
      );
    case "compacted": {
      const isOpen = opened.split(" ").includes("r");
      return (
        <div className="row compacted">
          <button type="button" className="fold" aria-expanded={isOpen} onClick={() => toggle(`r${rowKey}`)}>
            <span className={isOpen ? "chevron open" : "chevron"} aria-hidden="true">
              <ChevronIcon size={14} />
            </span>
            <span className="fold-text">{t(item.automatic ? "agent_transcript_compacted_auto" : "agent_transcript_compacted")}</span>
          </button>
          {isOpen && item.text ? (
            <div className="summary" dir="auto">
              {item.text}
            </div>
          ) : null}
        </div>
      );
    }
    case "tools":
      return <ToolRun item={item} rowKey={rowKey} opened={opened} toggle={toggle} />;
  }
});

function ToolRun({ item, rowKey, opened, toggle }: { item: Extract<Item, { t: "tools" }>; rowKey: number; opened: string; toggle: (id: string) => void }) {
  const isOpen = opened.split(" ").includes("r");
  return (
    <div className={item.failed > 0 ? "row tools has-failure" : "row tools"}>
      <button type="button" className="fold" aria-expanded={isOpen} onClick={() => toggle(`r${rowKey}`)}>
        <span className={isOpen ? "chevron open" : "chevron"} aria-hidden="true">
          <ChevronIcon size={14} />
        </span>
        <span className="fold-text" dir="auto">
          {item.summary}
        </span>
        {item.failed > 0 ? <span className="bad-badge">{tn("agent_web_failed_count", item.failed)}</span> : null}
      </button>
      {isOpen ? (
        <div className="steps">
          {item.steps.map((step, index) => (
            <StepView key={index} step={step} isOpen={opened.split(" ").includes(`o${index}`)} toggle={() => toggle(`o${rowKey}:${index}`)} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function StepView({ step, isOpen, toggle }: { step: Step; isOpen: boolean; toggle: () => void }) {
  if (step.t === "call") {
    return (
      <div className="call">
        <span className="name">{step.name}</span>
        {step.text ? <code dir="auto">{step.text}</code> : null}
      </div>
    );
  }
  const long = isLongOutput(step.text);
  const lines = step.text.split("\n").length;
  return (
    <div className="output">
      <pre className={["result", step.failed ? "failed" : "", long && !isOpen ? "clamped" : ""].filter(Boolean).join(" ")}>{step.text || t("agent_web_no_output")}</pre>
      {long ? (
        <button type="button" className="more" aria-expanded={isOpen} onClick={toggle}>
          {isOpen ? t("agent_web_show_less") : tn("agent_web_show_all_lines", lines)}
        </button>
      ) : null}
    </div>
  );
}

// ---- Markdown, as the server read it ----

export function Blocks({ blocks }: { blocks: Block[] }) {
  return (
    <>
      {blocks.map((block, index) => (
        <BlockView key={index} block={block} />
      ))}
    </>
  );
}

function BlockView({ block }: { block: Block }) {
  switch (block.b) {
    case "h": {
      const level = Math.min(Math.max(block.level, 1), 6);
      const Tag = `h${level}` as "h1";
      return (
        <Tag className="md-h">
          <Runs runs={block.runs} />
        </Tag>
      );
    }
    case "p":
      return (
        <p>
          <Runs runs={block.runs} />
        </p>
      );
    case "li":
      return (
        <div className="li" style={{ "--depth": String(block.depth) } as CSSProperties}>
          <span className="marker">{block.checked === undefined ? block.marker ?? "•" : block.checked ? "☑" : "☐"}</span>
          <span className="li-text">
            <Runs runs={block.runs} />
          </span>
        </div>
      );
    case "code":
      return <CodeBlock lang={block.lang} text={block.text} />;
    case "quote":
      return (
        <blockquote>
          <Runs runs={block.runs} />
        </blockquote>
      );
    case "hr":
      return <hr />;
    case "table":
      return (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                {block.header.map((cell, index) => (
                  <th key={index}>
                    <Runs runs={cell} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, rowIndex) => (
                <tr key={rowIndex}>
                  {row.map((cell, index) => (
                    <td key={index}>
                      <Runs runs={cell} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
  }
}

function Runs({ runs }: { runs: Run[] }) {
  return (
    <>
      {runs.map((run, index) => {
        let node: ReactNode = run.text;
        if (run.c) node = <code>{node}</code>;
        if (run.e) node = <em>{node}</em>;
        if (run.s) node = <strong>{node}</strong>;
        if (run.x) node = <s>{node}</s>;
        // The server keeps only web and mail links.
        if (run.href)
          node = (
            <a href={run.href} target="_blank" rel="noopener noreferrer">
              {node}
            </a>
          );
        return <span key={index}>{node}</span>;
      })}
    </>
  );
}

/** A code block: its language, a copy button, and lines that scroll sideways rather than wrap. */
function CodeBlock({ lang, text }: { lang: string | null; text: string }) {
  return (
    <div className="code-block">
      <div className="code-head">
        <span className="code-lang label">{lang ?? ""}</span>
        <CopyButton text={text} />
      </div>
      <pre className="code">
        <code data-lang={lang ?? undefined}>{text}</code>
      </pre>
    </div>
  );
}

export function CopyButton({ text, className }: { text: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <button
      type="button"
      className={className ? `copy-btn ${className}` : "copy-btn"}
      aria-label={t("agent_web_copy")}
      title={t("agent_web_copy")}
      onClick={() => {
        void copyText(text).then((done) => {
          if (!done) return;
          setCopied(true);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => setCopied(false), 1500);
        });
      }}
    >
      {copied ? <CheckIcon size={15} /> : <CopyIcon size={15} />}
    </button>
  );
}

/** What the reader opened in one row, as the row reads it: "r" for the row, "o<step>" for an output. */
export function openedOf(open: Set<string>, key: number): string {
  const parts: string[] = [];
  if (open.has(`r${key}`)) parts.push("r");
  const prefix = `o${key}:`;
  for (const id of open) if (id.startsWith(prefix)) parts.push(`o${id.slice(prefix.length)}`);
  return parts.join(" ");
}
