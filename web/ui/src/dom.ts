// Builds elements from data. Text always goes in as text, never as markup.

import { dateLocale, t } from "./l10n";

export type Child = Node | string | null | undefined | false;

const TEXT_FIELDS = new Set(["text", "search", "url", "email", "tel", "password", "number"]);

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Record<string, unknown> | null = null,
  ...children: (Child | Child[])[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (props) {
    for (const [key, value] of Object.entries(props)) {
      if (value === undefined || value === null || value === false) continue;
      if (key === "class") el.className = String(value);
      else if (key.startsWith("on") && typeof value === "function") el.addEventListener(key.slice(2), value as EventListener);
      else el.setAttribute(key, value === true ? "" : String(value));
    }
  }
  // A text field takes the direction of what is typed in it: Arabic and English both read right in any page language.
  // A switch or a checkbox has no text to take it from and keeps the page's.
  if (!el.hasAttribute("dir") && (tag === "textarea" || (tag === "input" && TEXT_FIELDS.has((el as HTMLInputElement).type)))) el.setAttribute("dir", "auto");
  append(el, children);
  return el;
}

export function append(el: Node, children: (Child | Child[])[]): void {
  for (const child of children.flat()) {
    if (child === null || child === undefined || child === false) continue;
    el.appendChild(typeof child === "string" ? document.createTextNode(child) : child);
  }
}

export function clear(el: Node): void {
  while (el.firstChild) el.removeChild(el.firstChild);
}

/** A short message over the page that goes by itself: every failed tap ends with one. */
export function toast(message: string): void {
  const el = h("div", { class: "toast", role: "status" }, message);
  document.body.appendChild(el);
  setTimeout(() => el.classList.add("gone"), 4200);
  setTimeout(() => el.remove(), 4700);
}

/**
 * Copies [text] to this computer's clipboard. A page served over plain http
 * (other than localhost) has no Clipboard API, so a hidden field's text is
 * copied there instead.
 */
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Refused: the field below may still do.
  }
  const field = h("textarea", { class: "offscreen", readonly: true, "aria-hidden": "true", tabindex: "-1" });
  field.value = text;
  document.body.appendChild(field);
  field.select();
  let done = false;
  try {
    done = document.execCommand("copy");
  } catch {
    done = false;
  }
  field.remove();
  if (!done) toast(t("agent_web_copy_failed"));
  return done;
}

/** Runs a tap's network work with the button busy at once, without locking anything else. */
export async function busy(button: HTMLButtonElement, work: () => Promise<unknown>): Promise<void> {
  if (button.classList.contains("busy")) return;
  button.classList.add("busy");
  button.setAttribute("aria-busy", "true");
  try {
    await work();
  } catch (error) {
    toast(error instanceof Error ? error.message : String(error));
  } finally {
    button.classList.remove("busy");
    button.removeAttribute("aria-busy");
  }
}

/**
 * When something last happened, in the page's language: now, minutes ago, the time today, yesterday's time, or the date.
 * On its own it starts as a label does ("Yesterday 10:05", "Vor 5 Minuten"); [inSentence] keeps the words as the
 * language writes them mid-sentence, as Android's DateUtils gives them: lowercasing them would also lower a German noun.
 */
export function relativeTime(seconds: number, inSentence = false): string {
  const text = when(seconds * 1000);
  return inSentence ? text : text.charAt(0).toLocaleUpperCase(dateLocale()) + text.slice(1);
}

function when(ms: number): string {
  const diff = Date.now() - ms;
  const minute = 60_000;
  const words = new Intl.RelativeTimeFormat(dateLocale(), { numeric: "auto" });
  if (diff < minute) return words.format(0, "second");
  if (diff < 60 * minute) return words.format(-Math.floor(diff / minute), "minute");
  const date = new Date(ms);
  const today = new Date();
  if (date.toDateString() === today.toDateString()) return clock(ms);
  const yesterday = new Date(today.getTime() - 86_400_000);
  if (date.toDateString() === yesterday.toDateString()) return `${words.format(-1, "day")} ${clock(ms)}`;
  return date.toLocaleDateString(dateLocale(), { month: "short", day: "numeric", year: date.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

export function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(dateLocale(), { hour: "numeric", minute: "2-digit" });
}

export interface Action { label: string; primary?: boolean; danger?: boolean; act?: () => void }

/** A modal dialog; Esc and a tap on the backdrop act as its first action, if [dismissible]. */
export function modal(title: string | null, body: HTMLElement | null, actions: Action[], dismissible = true, onDismiss?: () => void): HTMLDialogElement {
  const dialog = h("dialog", { class: "sheet" }) as HTMLDialogElement;
  const finish = (action?: Action): void => {
    dialog.close();
    dialog.remove();
    action?.act?.();
  };
  dialog.append(
    ...(title ? [h("h2", null, title)] : []),
    ...(body ? [body] : []),
    h(
      "div",
      { class: "sheet-actions" },
      ...actions.map((action) => {
        const b = h("button", { class: action.primary ? "primary" : action.danger ? "danger" : "" }, action.label);
        b.addEventListener("click", () => finish(action));
        return b;
      }),
    ),
  );
  dialog.addEventListener("cancel", (event) => {
    event.preventDefault();
    if (!dismissible) return;
    finish();
    onDismiss?.();
  });
  dialog.addEventListener("click", (event) => {
    // A tap outside the sheet: the dialog element itself, around its box.
    if (event.target !== dialog || !dismissible) return;
    const box = dialog.getBoundingClientRect();
    const inside = event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
    if (inside) return;
    finish();
    onDismiss?.();
  });
  document.body.appendChild(dialog);
  return dialog;
}
