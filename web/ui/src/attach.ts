// Files for a message, as the apps add them (AgentAttachments): chosen with
// the paperclip, pasted into the box or dropped on the page. The agent runs
// on the host and can't see this computer's files, so each one goes to the
// host's /tmp, and what names it goes into the message at the caret, where
// the person sees it before sending.

import { api, path } from "./api";
import { h, toast } from "./dom";
import { rtl, t, tn } from "./l10n";

/** As in the apps: each file is read into memory before it goes up. */
const MAX_BYTES = 32 * 1024 * 1024;
/** As many as the server takes at once. */
const MAX_FILES = 10;

export interface AttachOptions {
  hostId: string;
  kind: string;
  field: HTMLTextAreaElement;
  /** Whether files can be added now: the box shows. */
  ready: () => boolean;
  /** Files are going up, or have gone: the message is not complete while they go. */
  changed: (uploading: boolean) => void;
}

export interface Attacher {
  /** The paperclip and its file chooser, for the box. */
  controls: HTMLElement[];
  uploading(): boolean;
  dispose(): void;
}

/**
 * [reference] put between `start` and `end` of [text], set apart from the
 * words around it; and the caret past the space after it, as a completion
 * leaves it, so the next word typed is not taken for part of the path.
 */
export function inserting(reference: string, text: string, start = text.length, end = start): [string, number] {
  const from = Math.max(0, Math.min(start, text.length));
  const to = Math.max(from, Math.min(end, text.length));
  const before = text.slice(0, from);
  const after = text.slice(to);
  const lead = before === "" || /\s$/.test(before) ? "" : " ";
  const trail = /^\s/.test(after) ? "" : " ";
  const inserted = lead + reference + trail;
  // A space (or line break) already after it: the caret steps over that one.
  return [before + inserted + after, before.length + inserted.length + (trail === "" ? 1 : 0)];
}

/** A name for an image that came without one, as iOS names them: IMG_20261208-142233.png. */
export function imageName(type: string, sequence: number, date = new Date()): string {
  const two = (n: number): string => String(n).padStart(2, "0");
  const stamp = `${date.getFullYear()}${two(date.getMonth() + 1)}${two(date.getDate())}-${two(date.getHours())}${two(date.getMinutes())}${two(date.getSeconds())}`;
  const subtype = (type.split("/")[1] ?? "").split(/[+;]/)[0].replace(/[^a-z0-9]/gi, "").toLowerCase();
  const ext = subtype === "jpeg" ? "jpg" : subtype || "png";
  return sequence <= 1 ? `IMG_${stamp}.${ext}` : `IMG_${stamp}-${sequence}.${ext}`;
}

/**
 * Whether a paste is files rather than words. As in the apps, an image wins
 * over the text that often comes with it (a copied web image carries its
 * address); other files only when the text is nothing but their names, as a
 * file copied in Finder brings.
 */
export function pastesFiles(files: { name: string; type: string }[], text: string): boolean {
  if (files.length === 0) return false;
  if (files.some((file) => file.type.startsWith("image/"))) return true;
  return text.split(/\r\n|\r|\n/).every((line) => !line.trim() || files.some((file) => file.name === line.trim()));
}

export function attachFiles(o: AttachOptions): Attacher {
  const label = t("agent_terminal_attach");
  const button = h("button", { class: "attach", type: "button", "aria-label": label, title: label, "aria-haspopup": "menu" }, paperclip());
  const chooser = h("input", { type: "file", multiple: true, hidden: true, tabindex: "-1" });
  let uploading = false;
  let disposed = false;
  let menu: HTMLElement | null = null;

  function setUploading(next: boolean): void {
    uploading = next;
    button.classList.toggle("busy", next);
    button.toggleAttribute("aria-busy", next);
    if (!disposed) o.changed(next);
  }

  async function upload(files: File[]): Promise<void> {
    if (files.length === 0 || disposed) return;
    if (uploading) return toast(t("agent_terminal_paste_busy"));
    if (files.length > MAX_FILES) return toast(`${t("agent_terminal_paste_failed")}\n${tn("agent_web_files_at_a_time", MAX_FILES)}`);
    const large = files.find((file) => file.size > MAX_BYTES);
    if (large) return toast(t("agent_terminal_paste_too_large", large.name || t("agent_web_file"), MAX_BYTES / (1024 * 1024)));
    const form = new FormData();
    files.forEach((file, index) => form.append("file", file, file.name || imageName(file.type, index + 1)));
    setUploading(true);
    try {
      const reply = await api<{ references: string[] }>("POST", path("hosts", o.hostId, "agents", o.kind, "attachments"), form);
      if (!disposed) insert(reply.references.join(" "));
    } catch (error) {
      if (!disposed) toast(`${t("agent_terminal_paste_failed")}\n${error instanceof Error ? error.message : String(error)}`);
    } finally {
      setUploading(false);
    }
  }

  /** At the caret as it is now: what was typed while the files went up stays. */
  function insert(references: string): void {
    const field = o.field;
    const [text, caret] = inserting(references, field.value, field.selectionStart ?? field.value.length, field.selectionEnd ?? field.value.length);
    field.value = text;
    field.setSelectionRange(caret, caret);
    // The box grows, and the completion list looks at the caret again.
    field.dispatchEvent(new Event("input", { bubbles: true }));
    // On a phone the keyboard stays down until the person taps the box.
    if (window.matchMedia("(hover: hover) and (pointer: fine)").matches) field.focus();
  }

  // ---- The paperclip's menu, as in the apps: what it does, then the ways to add ----

  function closeMenu(): void {
    menu?.remove();
    menu = null;
    button.setAttribute("aria-expanded", "false");
  }

  function menuItem(title: string, act: () => void): HTMLButtonElement {
    const item = h("button", { class: "menu-item", role: "menuitem", type: "button" }, h("span", { class: "menu-text" }, h("span", { class: "menu-title" }, title)));
    item.addEventListener("click", (event) => {
      event.stopPropagation();
      closeMenu();
      act();
    });
    return item;
  }

  function openMenu(): void {
    if (menu) return closeMenu();
    if (uploading) return toast(t("agent_terminal_paste_busy"));
    const items: HTMLElement[] = [h("div", { class: "menu-hint" }, t("agent_terminal_attach_hint"))];
    // Reading the clipboard takes a secure page (https or localhost); without one, paste into the box.
    if (typeof navigator.clipboard?.read === "function") items.push(menuItem(t("agent_terminal_attach_paste"), () => void pasteFromClipboard()));
    items.push(menuItem(t("agent_terminal_attach_files"), () => chooser.click()));
    const panel = h("div", { class: "menu-panel attach-menu", role: "menu", "aria-label": label }, ...items);
    menu = h("div", { class: "menu-layer" }, panel);
    menu.addEventListener("click", (event) => {
      if (event.target === menu) closeMenu();
    });
    menu.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        closeMenu();
        button.focus();
      }
    });
    document.body.appendChild(menu);
    button.setAttribute("aria-expanded", "true");
    // Above the paperclip at the foot of the page (a session's box), under it higher up (New session's message).
    const at = button.getBoundingClientRect();
    if (at.top > window.innerHeight / 2) panel.style.bottom = `${Math.round(window.innerHeight - at.top + 6)}px`;
    else panel.style.top = `${Math.round(at.bottom + 6)}px`;
    if (rtl()) panel.style.right = `${Math.max(8, Math.round(window.innerWidth - at.right))}px`;
    else panel.style.left = `${Math.max(8, Math.round(at.left))}px`;
    panel.querySelector<HTMLButtonElement>(".menu-item")?.focus();
  }

  async function pasteFromClipboard(): Promise<void> {
    let files: File[] = [];
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find((type) => !type.startsWith("text/"));
        if (!type) continue;
        const blob = await item.getType(type);
        files.push(new File([blob], imageName(type, files.length + 1), { type }));
      }
    } catch (error) {
      return toast(`${t("agent_terminal_paste_failed")}\n${error instanceof Error ? error.message : String(error)}`);
    }
    if (files.length === 0) return toast(t("agent_terminal_paste_failed"));
    await upload(files);
  }

  button.addEventListener("click", openMenu);
  chooser.addEventListener("change", () => {
    const files = Array.from(chooser.files ?? []);
    // The same file can be chosen again.
    chooser.value = "";
    void upload(files);
  });

  // ---- Pasted into the box ----

  function onPaste(event: ClipboardEvent): void {
    const data = event.clipboardData;
    if (!data) return;
    const files = Array.from(data.files);
    if (!pastesFiles(files, data.getData("text/plain"))) return;
    event.preventDefault();
    void upload(files);
  }
  o.field.addEventListener("paste", onPaste);

  // ---- Dropped on the page ----

  const overlay = h(
    "div",
    { class: "drop-overlay", hidden: true, "aria-hidden": "true" },
    h("div", { class: "drop-card" }, h("div", { class: "drop-title" }, label), h("div", { class: "drop-hint" }, t("agent_terminal_attach_hint"))),
  );
  document.body.appendChild(overlay);
  let depth = 0;
  const carriesFiles = (event: DragEvent): boolean => Array.from(event.dataTransfer?.types ?? []).includes("Files");

  function onDragEnter(event: DragEvent): void {
    if (!carriesFiles(event)) return;
    depth += 1;
    overlay.hidden = !o.ready();
  }
  function onDragOver(event: DragEvent): void {
    if (!carriesFiles(event)) return;
    // Taken here even where it can't be added: the browser would open the file in place of the page.
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = o.ready() ? "copy" : "none";
  }
  function onDragLeave(event: DragEvent): void {
    if (!carriesFiles(event)) return;
    depth = Math.max(0, depth - 1);
    if (depth === 0) overlay.hidden = true;
  }
  function onDrop(event: DragEvent): void {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    depth = 0;
    overlay.hidden = true;
    if (o.ready()) void upload(Array.from(event.dataTransfer?.files ?? []));
  }
  window.addEventListener("dragenter", onDragEnter);
  window.addEventListener("dragover", onDragOver);
  window.addEventListener("dragleave", onDragLeave);
  window.addEventListener("drop", onDrop);

  return {
    controls: [button, chooser],
    uploading: () => uploading,
    dispose() {
      disposed = true;
      closeMenu();
      overlay.remove();
      o.field.removeEventListener("paste", onPaste);
      window.removeEventListener("dragenter", onDragEnter);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    },
  };
}

/** A paperclip, drawn here: two loops of wire, slanted. */
function paperclip(): SVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "attach-icon");
  svg.setAttribute("aria-hidden", "true");
  const wire = document.createElementNS(ns, "path");
  wire.setAttribute("d", "M10 9v6a2 2 0 0 0 4 0V6a3.5 3.5 0 0 0-7 0v10.5a5 5 0 0 0 10 0V9");
  wire.setAttribute("transform", "rotate(40 12 12)");
  wire.setAttribute("fill", "none");
  wire.setAttribute("stroke", "currentColor");
  wire.setAttribute("stroke-width", "1.7");
  wire.setAttribute("stroke-linecap", "round");
  wire.setAttribute("stroke-linejoin", "round");
  svg.appendChild(wire);
  return svg;
}
