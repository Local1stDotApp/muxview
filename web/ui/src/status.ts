// The title of a running session, as in the apps: a click shows what its
// terminal shows around the input box (Claude Code's status line and mode,
// Codex's footer), read when it opens and every 2 seconds while it is open.
// A dialog up hides the box; what was read last stays.

import { api } from "./api";
import { h } from "./dom";
import { t } from "./l10n";

export interface StatusLines {
  /** The title's text. */
  title(text: string): void;
  /** Whether the agent runs: only then does the title offer its lines. */
  running(yes: boolean): void;
  close(): void;
}

export function statusLines(bar: HTMLElement, base: string): StatusLines {
  const holder = bar.querySelector(".title") as HTMLElement;
  const text = h("span", { class: "title-text" }, holder.textContent ?? "");
  const chevron = h("span", { class: "title-more", "aria-hidden": "true", hidden: true }, "⌄");
  holder.replaceChildren(text, chevron);
  const panel = h("div", { class: "status-lines", hidden: true });
  bar.appendChild(panel);
  let live = false;
  let open = false;
  let timer = 0;
  let lines: string[] | null = null;
  let read = false;

  function draw(): void {
    panel.replaceChildren(
      read ? h("pre", null, lines && lines.length > 0 ? lines.join("\n") : "—") : h("span", { class: "spinner", "aria-hidden": "true" }),
    );
  }

  async function look(): Promise<void> {
    if (!open) return;
    try {
      const answer = await api<{ lines: string[] | null }>("GET", `${base}/status-lines`);
      if (answer.lines) lines = answer.lines;
    } catch {
      // What was read last stays.
    }
    read = true;
    if (!open) return;
    draw();
    timer = window.setTimeout(() => void look(), 2_000);
  }

  function show(): void {
    open = true;
    lines = null;
    read = false;
    panel.hidden = false;
    holder.setAttribute("aria-expanded", "true");
    draw();
    void look();
  }

  function hide(): void {
    open = false;
    window.clearTimeout(timer);
    panel.hidden = true;
    if (live) holder.setAttribute("aria-expanded", "false");
  }

  function toggle(): void {
    if (!live) return;
    if (open) hide();
    else show();
  }

  holder.addEventListener("click", toggle);
  holder.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    toggle();
  });
  const outside = (event: Event): void => {
    if (open && !panel.contains(event.target as Node) && !holder.contains(event.target as Node)) hide();
  };
  const onKey = (event: KeyboardEvent): void => {
    if (open && event.key === "Escape") hide();
  };
  document.addEventListener("pointerdown", outside, true);
  document.addEventListener("keydown", onKey);

  return {
    title(words) {
      if (text.textContent !== words) text.textContent = words;
    },
    running(yes) {
      if (yes === live) return;
      live = yes;
      chevron.hidden = !yes;
      holder.classList.toggle("opens", yes);
      if (yes) {
        holder.setAttribute("role", "button");
        holder.tabIndex = 0;
        holder.title = t("agent_terminal_status");
        holder.setAttribute("aria-expanded", "false");
      } else {
        hide();
        holder.removeAttribute("role");
        holder.removeAttribute("tabindex");
        holder.removeAttribute("title");
        holder.removeAttribute("aria-expanded");
      }
    },
    close() {
      hide();
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", onKey);
      panel.remove();
    },
  };
}
