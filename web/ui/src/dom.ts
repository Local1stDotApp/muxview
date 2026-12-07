// Builds elements from data. Text always goes in as text, never as markup.

export type Child = Node | string | null | undefined | false;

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
  if (!done) toast("Couldn't copy to the clipboard");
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

export function relativeTime(seconds: number): string {
  const ms = seconds * 1000;
  const diff = Date.now() - ms;
  const minute = 60_000;
  if (diff < minute) return "Just now";
  if (diff < 60 * minute) return `${Math.floor(diff / minute)} min ago`;
  const date = new Date(ms);
  const today = new Date();
  if (date.toDateString() === today.toDateString()) return clock(ms);
  const yesterday = new Date(today.getTime() - 86_400_000);
  if (date.toDateString() === yesterday.toDateString()) return `Yesterday ${clock(ms)}`;
  return date.toLocaleDateString([], { month: "short", day: "numeric", year: date.getFullYear() === today.getFullYear() ? undefined : "numeric" });
}

export function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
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
