// Completion in the message box, as the CLIs complete what is typed into
// their own: `/` at the start offers the agent's commands, `@` before a word
// offers files and folders, and for Claude Code the next message it suggests
// in its empty box. The list floats above the box, inside the composer.
//
// Keys, as in the CLIs' menus: ↑ and ↓ move, Tab takes the row, Enter takes
// it (and sends a command, as the CLI runs it), Esc closes the list until the
// word changes. Tab with an empty box takes the suggestion. A tap takes a row.

import { api } from "./api";
import { apply, type Item, sameToken, type Token, token } from "./completion-text";
import { h } from "./dom";
import { t } from "./l10n";

export interface Completer {
  /** What Herdr says of the agent, from the conversation's live events. */
  live(running: boolean, status: string | undefined): void;
  dispose(): void;
}

interface Options {
  field: HTMLTextAreaElement;
  composer: HTMLElement;
  /** The row with the field in it; the list goes above it. */
  box: HTMLElement;
  /** The session's API path. */
  base: string;
  kind: string;
  send: () => void;
  grow: () => void;
  /** A keyboard with arrow keys is at hand, so the first row starts picked and Enter sends. */
  keyboard: boolean;
  /** The page's Send button: a message sent ends the suggestion. */
  sendButton: HTMLElement;
}

let lists = 0;

export function attachCompletion(o: Options): Completer {
  const { field } = o;
  const id = `completion-${++lists}`;
  const list = h("div", { class: "completion", role: "listbox", id, "aria-label": t("agent_completion_list"), hidden: true });
  o.composer.insertBefore(list, o.box);
  field.setAttribute("role", "combobox");
  field.setAttribute("aria-autocomplete", "list");
  field.setAttribute("aria-controls", id);
  field.setAttribute("aria-expanded", "false");

  let word: Token | null = null;
  let items: Item[] = [];
  let active = -1;
  /** The word Esc closed the list on; it stays closed until the word changes. */
  let dismissed: Token | null = null;
  let asked = 0;
  let timer = 0;
  let slow = 0;
  let suggestion: string | null = null;
  let suggestionShut = false;
  let looks: number[] = [];
  let working = true;
  let disposed = false;

  const open = (): boolean => !list.hidden;
  /** Find takes the box's place, and a session that is not running has no field. */
  const boxShown = (): boolean => !field.hidden && !o.box.hidden;

  function show(rows: HTMLElement[]): void {
    list.replaceChildren(...rows);
    list.hidden = rows.length === 0;
    field.setAttribute("aria-expanded", String(!list.hidden));
    if (list.hidden) field.removeAttribute("aria-activedescendant");
  }

  function close(): void {
    window.clearTimeout(timer);
    window.clearTimeout(slow);
    asked++;
    word = null;
    items = [];
    active = -1;
    show([]);
    showSuggestion();
  }

  function note(text: string): HTMLElement {
    return h("div", { class: "completion-row note", role: "option", "aria-disabled": "true" }, text);
  }

  function draw(): void {
    show(
      items.map((item, index) => {
        const row = h(
          "div",
          { class: "completion-row", role: "option", id: `${id}-${index}`, "aria-selected": String(index === active) },
          h("span", { class: "label" }, item.label),
          item.hint ? h("span", { class: "hint" }, item.hint) : null,
          item.tag ? h("span", { class: "tag" }, item.tag) : null,
          item.detail ? h("span", { class: "detail" }, item.detail) : null,
        );
        row.addEventListener("click", () => pick(index, false));
        return row;
      }),
    );
    if (active >= 0) {
      field.setAttribute("aria-activedescendant", `${id}-${active}`);
      list.children[active]?.scrollIntoView({ block: "nearest" });
    } else {
      field.removeAttribute("aria-activedescendant");
    }
  }

  /** Looks at the word the cursor is in, and asks the server for its rows when it changed. */
  function refresh(): void {
    if (disposed) return;
    const next = field.selectionStart === field.selectionEnd ? token(field.value, field.selectionStart ?? 0) : null;
    if (next === null || !boxShown()) {
      if (word !== null || open()) close();
      else showSuggestion();
      return;
    }
    // Typing puts the suggestion away at once, as in the CLI's box.
    if (list.querySelector(".suggestion")) show([]);
    if (sameToken(next, word) && open()) return;
    if (sameToken(next, dismissed)) return;
    dismissed = null;
    word = next;
    const ask = ++asked;
    window.clearTimeout(timer);
    window.clearTimeout(slow);
    // Commands come from the server's memory; files may need a look on the host.
    timer = window.setTimeout(() => void load(ask, next), next.kind === "command" ? 40 : 120);
  }

  async function load(ask: number, wanted: Token): Promise<void> {
    if (wanted.kind === "file") {
      slow = window.setTimeout(() => {
        if (ask === asked && items.length === 0) show([note(t("agent_completion_looking"))]);
      }, 350);
    }
    try {
      const query = new URLSearchParams({ type: wanted.kind, word: wanted.query });
      const reply = await api<{ items: Item[] }>("GET", `${o.base}/complete?${query}`);
      if (ask !== asked || disposed) return;
      window.clearTimeout(slow);
      items = reply.items;
      // No match closes the list, as the CLIs' menus close.
      active = items.length > 0 && o.keyboard ? 0 : -1;
      if (items.length === 0) show([]);
      else draw();
    } catch (error) {
      if (ask !== asked || disposed) return;
      window.clearTimeout(slow);
      items = [];
      active = -1;
      show([note(error instanceof Error ? error.message : String(error))]);
    }
  }

  function pick(index: number, byEnter: boolean): void {
    const item = items[index];
    if (!item || word === null) return;
    const edit = apply(field.value, word, item.insert);
    const sends = byEnter && item.enterSends;
    field.value = sends ? edit.text.replace(/\s+$/, "") : edit.text;
    field.focus();
    field.setSelectionRange(edit.cursor, edit.cursor);
    o.grow();
    close();
    if (sends) {
      o.send();
      return;
    }
    // A folder goes on listing what is inside it.
    if (item.opensFolder) refresh();
  }

  function move(step: number): void {
    if (items.length === 0) return;
    active = active < 0 ? (step > 0 ? 0 : items.length - 1) : (active + step + items.length) % items.length;
    draw();
  }

  // ---- Claude Code's suggested next message ----

  function showSuggestion(): void {
    if (open() && word !== null) return;
    const shows = suggestion !== null && !suggestionShut && field.value === "" && boxShown();
    if (!shows) {
      if (list.querySelector(".suggestion")) show([]);
      return;
    }
    const row = h(
      "div",
      { class: "completion-row suggestion", role: "option", id: `${id}-s`, "aria-selected": "false", title: t("agent_completion_use_suggestion") },
      h("span", { class: "label" }, suggestion),
      o.keyboard ? h("span", { class: "keycap" }, "Tab") : null,
    );
    row.addEventListener("click", takeSuggestion);
    show([row]);
  }

  function takeSuggestion(): void {
    if (suggestion === null) return;
    field.value = suggestion;
    field.focus();
    field.setSelectionRange(field.value.length, field.value.length);
    o.grow();
    show([]);
  }

  async function lookForSuggestion(): Promise<void> {
    if (working || disposed) return;
    try {
      const reply = await api<{ suggestion: string | null }>("GET", `${o.base}/suggestion`);
      if (working || disposed || !reply.suggestion) return;
      if (reply.suggestion !== suggestion) suggestionShut = false;
      suggestion = reply.suggestion;
      looks.forEach((look) => window.clearTimeout(look));
      looks = [];
      showSuggestion();
    } catch {
      // A suggestion is a nicety: without one the box is as it was.
    }
  }

  // ---- Events ----

  function dropSuggestion(): void {
    suggestion = null;
    looks.forEach((look) => window.clearTimeout(look));
    looks = [];
    if (list.querySelector(".suggestion")) show([]);
  }

  // Before the page's own keys, so Enter picks a row instead of sending.
  field.addEventListener("keydown", (event) => {
    if (event.isComposing || event.keyCode === 229) return;
    if (!open() || word === null) {
      // The page sends on Enter: what was suggested is past.
      if (event.key === "Enter" && !event.shiftKey && o.keyboard && field.value.trim()) {
        dropSuggestion();
        return;
      }
      const suggested = open() && list.querySelector(".suggestion") !== null;
      if (suggested && event.key === "Tab" && !event.shiftKey && field.value === "") {
        takeSuggestion();
      } else if (suggested && event.key === "Escape") {
        suggestionShut = true;
        show([]);
      } else {
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      return;
    }
    switch (event.key) {
      case "ArrowDown":
        move(1);
        break;
      case "ArrowUp":
        move(-1);
        break;
      case "Tab":
        if (event.shiftKey || items.length === 0) return;
        pick(active >= 0 ? active : 0, false);
        break;
      case "Enter":
        if (event.shiftKey || active < 0) return;
        pick(active, true);
        break;
      case "Escape":
        dismissed = word;
        close();
        break;
      default:
        return;
    }
    event.preventDefault();
    event.stopImmediatePropagation();
  });
  const onInput = (): void => refresh();
  const onKeyUp = (event: KeyboardEvent): void => {
    if (["ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"].includes(event.key)) refresh();
  };
  field.addEventListener("input", onInput);
  field.addEventListener("keyup", onKeyUp);
  field.addEventListener("click", onInput);
  field.addEventListener("focus", onInput);
  // A click on a row keeps the focus in the box; leaving the box closes the list.
  list.addEventListener("mousedown", (event) => event.preventDefault());
  const onBlur = (): void => {
    if (word !== null || (open() && !list.querySelector(".suggestion"))) close();
  };
  field.addEventListener("blur", onBlur);
  o.sendButton.addEventListener("click", dropSuggestion);
  // The list goes with the box: when Find takes its place, the rows and the suggestion go too.
  const boxWatch = new MutationObserver(() => (boxShown() ? showSuggestion() : close()));
  boxWatch.observe(o.box, { attributes: true, attributeFilter: ["hidden"] });

  return {
    live(running, status) {
      const busy = !running || status === "working" || status === "blocked";
      if (busy) {
        working = true;
        dropSuggestion();
        return;
      }
      if (!working) return;
      working = false;
      if (o.kind !== "claude") return;
      // Claude Code writes its suggestion a moment after the turn ends.
      looks = [800, 2500, 6000].map((ms) => window.setTimeout(() => void lookForSuggestion(), ms));
    },
    dispose() {
      disposed = true;
      window.clearTimeout(timer);
      window.clearTimeout(slow);
      looks.forEach((look) => window.clearTimeout(look));
      field.removeEventListener("input", onInput);
      field.removeEventListener("keyup", onKeyUp);
      field.removeEventListener("click", onInput);
      field.removeEventListener("focus", onInput);
      field.removeEventListener("blur", onBlur);
      o.sendButton.removeEventListener("click", dropSuggestion);
      boxWatch.disconnect();
      list.remove();
    },
  };
}
