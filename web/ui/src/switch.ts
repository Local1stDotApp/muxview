// Switching a running session's permissions, model and effort from the page,
// with the agent's own keys and pickers, as the apps do. The menu under More
// offers what the agent can switch: Claude Code's modes, models and efforts;
// Codex's presets, its own /model picker and Plan mode; Grok Build's and the
// Antigravity CLI's modes and their own /model and /effort pickers, whose
// steps show in the agent's words. Before Continue, the same menu sets what
// the agent starts with.

import { ApiError, api, path } from "./api";
import type { Head, Live } from "./api";
import { h, toast } from "./dom";
import { t } from "./l10n";
import { agentName, effortTitle, modeDetail, modeTitle, modelDetail, modelTitle, savedOptions, saveOptions } from "./options";
import type { ModelChoice, StartChoices, StartOptions } from "./options";

/** What the agent's screen shows the session runs. */
interface Settings {
  mode?: string | null;
  model?: string | null;
  effort?: string | null;
  plan?: boolean;
  background?: number;
  /** Grok Build and the Antigravity CLI: the file each switch makes the agent save in. */
  saves?: { modes: Record<string, string | null>; picker: string | null };
}

interface StepRow { label: string; detail: string | null; marks: string[] }
interface PickerStep { token: number; title?: string; choice?: "model" | "window" | "effort"; rows: StepRow[] }
interface Question { title: string; message: string; choices: { key: string; label: string }[] }
interface Bypass { command?: string; options?: StartOptions; needsStart?: boolean }
interface Outcome {
  done?: boolean;
  closed?: boolean;
  settings?: Settings | null;
  effort?: string | null;
  question?: Question;
  step?: PickerStep;
  bypass?: Bypass;
}

export interface SwitchPage {
  /** The session's API path. */
  base: string;
  hostId: string;
  kind: string;
  hostName(): string;
  live(): Live | null;
  head(): Head | null;
  /**
   * While a switch runs or a picker is open the page holds its messages:
   * typed into the agent then, they would land in its menu.
   */
  holding(on: boolean): void;
  /** The line under the title changed. */
  changed(): void;
  /** Find in the conversation, offered first in the menu while the conversation shows. */
  find: { can(): boolean; start(): void };
}

export interface Switcher {
  /** More, for the top bar. */
  button: HTMLButtonElement;
  /** The line under the title: the model, effort and mode, as switches here set them. */
  subtitle(): string | null;
  /** A turn ended or the agent came up: what its screen shows now. */
  liveChanged(previous: Live | null, next: Live): void;
  /** The log moved on: what a switch set gives way to what the log names (and Find can show). */
  headChanged(): void;
  close(): void;
}

// The log names the model and effort of its latest answer, and the mode of
// its latest record: a read or a switch holds until the log names newer ones.
const answerKey = (head: Head | null): string => JSON.stringify([head?.run?.model ?? null, head?.run?.effort ?? null]);
const modeKey = (head: Head | null): string | null => head?.run?.mode ?? null;

const idleStatus = (live: Live | null): boolean => live?.status === "idle" || live?.status === "done";
const blockedStatus = (live: Live | null): boolean => live?.status === "blocked";
const runningAgent = (live: Live | null): boolean => live?.herdr === "running" && Boolean(live.agent);

export function switcher(page: SwitchPage): Switcher {
  const kind = page.kind;
  const name = agentName(kind);
  const button = h("button", { class: "more", "aria-label": t("agent_more"), title: t("agent_more"), "aria-haspopup": "menu", hidden: true }, "⋯");
  let menu: HTMLElement | null = null;

  // What the screen showed last, and what the log named then: once the log
  // names a newer answer (or mode), that is the session's.
  let settings: Settings | null = null;
  let settingsAnswer: string | null = null;
  let settingsMode: string | null = null;
  // Claude Code: a model or effort switched here, until an answer names one.
  let switchedModel: string | null = null;
  let switchedEffort: string | null = null;
  let switchedRun: string | null = null;
  // Codex: the preset switched here, until the log names another mode.
  let switchedPreset: string | null = null;
  let switchedPresetMode: string | null = null;
  // Grok Build and the Antigravity CLI: the files the person agreed the agent saves in.
  const savesAgreed = new Set<string>();
  let choices: { modes?: string[]; models?: string[]; efforts?: string[] } = {};
  let startChoices: StartChoices | null = null;
  let switching = false;
  let readAgent: string | null = null;
  let reading = false;

  /** The screen's model and effort, while no answer has come since it was read. */
  function freshAnswer(): Settings | null {
    return settings && settingsAnswer === answerKey(page.head()) ? settings : null;
  }

  /** The screen's mode, while the log names no newer one. */
  function freshMode(): Settings | null {
    return settings && settingsMode === modeKey(page.head()) ? settings : null;
  }

  // ---- What the session runs ----

  function shownMode(): string | null {
    const run = page.head()?.run;
    if (kind === "grok" || kind === "agy") return settings?.mode ?? run?.mode ?? null;
    if (kind === "codex") return switchedPreset && switchedPresetMode === modeKey(page.head()) ? switchedPreset : run?.mode ?? null;
    return freshMode()?.mode ?? run?.mode ?? null;
  }

  function shownEffort(): string | null {
    const run = page.head()?.run;
    if (kind === "grok" || kind === "agy") return settings?.effort ?? run?.effort ?? null;
    if (kind === "codex") {
      // Codex says "default" for no effort: a fresh footer without one has none.
      const read = freshAnswer();
      return read ? read.effort ?? null : run?.effort ?? null;
    }
    return switchedEffort ?? freshAnswer()?.effort ?? run?.effort ?? null;
  }

  /** Claude Code's model by the alias its picker lists (`opus`). */
  function shownModelAlias(): string | null {
    if (switchedModel) return switchedModel;
    const id = page.head()?.run?.model?.toLowerCase();
    return id ? (choices.models ?? ["opus", "sonnet", "haiku", "fable"]).find((alias) => id.includes(alias)) ?? null : null;
  }

  function shownModelName(): string | null {
    const run = page.head()?.run;
    if (kind === "grok" || kind === "agy") return settings?.model ?? run?.modelName ?? null;
    if (kind === "codex") return freshAnswer()?.model ?? run?.modelName ?? null;
    return switchedModel ? modelTitle(switchedModel, kind) : run?.modelName ?? null;
  }

  function subtitle(): string | null {
    const parts = [shownModelName(), (() => {
      const effort = shownEffort();
      return effort ? t("agent_effort_value", effortTitle(effort)) : null;
    })()];
    // Codex shows Plan mode before its permissions.
    if (kind === "codex" && settings?.plan) parts.push(t("agent_mode_plan"));
    const mode = shownMode();
    if (mode) parts.push(modeTitle(mode));
    const line = parts.filter((part): part is string => Boolean(part)).join(" · ");
    return line || null;
  }

  function note(read: Settings | null | undefined): void {
    if (!read) return;
    settings = read;
    settingsAnswer = answerKey(page.head());
    settingsMode = modeKey(page.head());
    page.changed();
  }

  /** Reads what the agent's screen shows; [tries] waits for a menu to close. */
  async function read(tries = 1): Promise<void> {
    if (reading && tries <= 1) return;
    reading = true;
    try {
      const found = await api<{ settings: Settings | null; choices: typeof choices }>("GET", `${page.base}/settings?tries=${tries}`);
      choices = found.choices ?? choices;
      note(found.settings);
    } catch {
      // A read that did not reach the agent leaves the log's words.
    } finally {
      reading = false;
    }
  }

  // ---- The words for a switch that did not go through ----

  function failure(error: unknown, choice: string | null): string {
    const code = error instanceof ApiError ? error.code : undefined;
    const message = error instanceof Error ? error.message : String(error);
    if (kind === "grok" || kind === "agy") {
      switch (code) {
        case "menu_missing": return t("agent_live_switch_no_menu", name);
        case "choice_missing": return t("agent_live_switch_no_choice", name, choice ?? "");
        case "agent_blocked": return t("agent_live_switch_when_idle", name);
        case "input_not_empty": return t("agent_live_switch_box_not_empty", name);
      }
    } else if (kind === "codex") {
      switch (code) {
        case "menu_missing": return t("agent_codex_switch_no_menu");
        case "choice_missing": return t("agent_codex_switch_no_choice", choice ?? "");
        case "agent_blocked": return t("agent_codex_switch_when_idle");
        case "input_not_empty": return t("agent_codex_switch_box_not_empty");
      }
    } else {
      switch (code) {
        case "menu_missing": return t("agent_switch_no_menu");
        case "choice_missing": return t("agent_switch_no_choice", choice ?? "");
        case "restart_failed": return t("agent_restart_failed");
        case "agent_blocked": return t("agent_switch_when_idle");
        case "input_not_empty": return t("agent_switch_box_not_empty");
      }
    }
    return message;
  }

  // ---- Running a switch ----

  function setSwitching(on: boolean): void {
    switching = on;
    button.classList.toggle("busy", on);
    button.toggleAttribute("aria-busy", on);
    button.setAttribute("aria-label", on ? t("agent_switching") : t("agent_more"));
    page.holding(on || picking);
  }

  let picking = false;
  function setPicking(on: boolean): void {
    picking = on;
    page.holding(switching || on);
  }

  /**
   * Runs one call to the agent with the spinner in More; null when it failed
   * (and said why). [next] runs before the page's messages are let go, so a
   * picker or question it opens holds them on.
   */
  async function run<T>(work: () => Promise<T>, choice: string | null, next?: (result: T) => void): Promise<T | null> {
    if (switching) return null;
    closeMenu();
    setSwitching(true);
    try {
      const result = await work();
      next?.(result);
      return result;
    } catch (error) {
      toast(failure(error, choice));
      return null;
    } finally {
      setSwitching(false);
    }
  }

  async function switchTo(what: string, value: string, title: string, applied: (outcome: Outcome) => void, extra: Record<string, unknown> = {}): Promise<void> {
    await run(() => api<Outcome>("POST", `${page.base}/switch`, { what, value, ...extra }), title, (outcome) => follow(outcome, applied));
  }

  /** Goes on from a switch: Claude Code's question, a picker's next step, or what it set. */
  function follow(outcome: Outcome, applied: (outcome: Outcome) => void): void {
    if (outcome.question) {
      askQuestion(outcome.question, () => applied(outcome));
    } else if (outcome.step) {
      showStep(outcome.step, applied);
    } else if (outcome.bypass) {
      offerRestart(outcome.bypass);
    } else if (outcome.done) {
      applied(outcome);
      note(outcome.settings);
      // Claude Code's footer after a pick: a new model comes with its own effort.
      if (kind === "claude" && !outcome.settings) void read(12);
      page.changed();
    }
  }

  // Claude Code.

  function switchClaudeMode(mode: string): void {
    void switchTo("mode", mode, modeTitle(mode), () => {}, {
      // Should Bypass need a restart, the effort and model the session runs at go along.
      effort: shownEffort(),
      model: switchedModel,
    });
  }

  function switchClaudeModel(alias: string): void {
    void switchTo("model", alias, modelTitle(alias, kind), (outcome) => {
      switchedModel = alias;
      // The picker sets the model's own default effort along with it.
      switchedEffort = outcome.effort ?? null;
      switchedRun = answerKey(page.head());
      if (settings) settings = { ...settings, effort: null };
    });
  }

  function switchClaudeEffort(level: string): void {
    void switchTo("effort", level, effortTitle(level), (outcome) => {
      switchedEffort = outcome.effort ?? level;
      switchedRun = answerKey(page.head());
    });
  }

  // Codex.

  function switchCodexPreset(preset: string): void {
    void switchTo("mode", preset, modeTitle(preset), () => {
      switchedPreset = preset;
      switchedPresetMode = modeKey(page.head());
    });
  }

  function setCodexPlan(on: boolean): void {
    void switchTo("plan", on ? "on" : "off", t("agent_mode_plan"), () => {});
  }

  async function openPicker(choice: "model" | "effort"): Promise<void> {
    await run(() => api<Outcome>("POST", `${page.base}/picker`, { choice }), null, (outcome) => follow(outcome, () => {}));
  }

  // Grok Build and the Antigravity CLI save some switches as their defaults, as at the desk: asked once a file.
  function confirmSaves(file: string | null | undefined, keys: string, go: () => void): void {
    if (!file || savesAgreed.has(file)) return go();
    closeMenu();
    const dialog = modal(
      t("agent_switch_saves_title", name),
      h("p", null, t("agent_switch_saves_message", name, file, page.hostName(), keys)),
      [
        { label: t("agent_cancel") },
        {
          label: t("agent_switch_saves_continue"),
          primary: true,
          act: () => {
            savesAgreed.add(file);
            go();
          },
        },
      ],
    );
    dialog.showModal();
  }

  function switchLiveMode(mode: string): void {
    const file = settings?.saves?.modes?.[mode] ?? (kind === "grok" ? "~/.grok/config.toml" : null);
    confirmSaves(file, "Shift+Tab", () => void switchTo("mode", mode, modeTitle(mode), () => {}));
  }

  function openLivePicker(choice: "model" | "effort"): void {
    const file = settings?.saves ? settings.saves.picker : kind === "grok" ? "~/.grok/config.toml" : "~/.gemini/antigravity-cli/settings.json";
    confirmSaves(file, choice === "effort" ? "/effort" : "/model", () => void openPicker(choice));
  }

  // ---- Dialogs ----

  interface Action { label: string; primary?: boolean; danger?: boolean; act?: () => void }

  /** A modal dialog; Esc and a tap on the backdrop act as its first action, if [dismissible]. */
  function modal(title: string | null, body: HTMLElement | null, actions: Action[], dismissible = true, onDismiss?: () => void): HTMLDialogElement {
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

  /**
   * Claude Code's own question before a switch ("Switch model?"), with its own
   * answers in its order; the first goes ahead. Claude Code waits on it, so it
   * must be answered, and the page's messages wait too.
   */
  function askQuestion(question: Question, applied: () => void): void {
    setPicking(true);
    const dialog = modal(
      question.title,
      question.message ? h("p", { class: "pre" }, question.message) : null,
      question.choices.map((choice, index) => ({
        label: choice.label,
        primary: index === 0,
        act: () => void answer(choice.key, index === 0 ? applied : null),
      })),
      false,
    );
    dialog.showModal();
  }

  async function answer(key: string, applied: (() => void) | null): Promise<void> {
    const call = run(() => api<{ ok: boolean }>("POST", `${page.base}/answer`, { key }), null, () => {
      if (!applied) return;
      applied();
      void read(12);
      page.changed();
    });
    setPicking(false);
    await call;
  }

  /** One step of the agent's own picker, its rows in its words; Cancel closes the picker there too. */
  function showStep(step: PickerStep, applied: (outcome: Outcome) => void): void {
    setPicking(true);
    const title = step.title ?? (step.choice === "window" ? t("agent_context_window") : step.choice === "effort" ? t("agent_effort") : t("agent_model"));
    let settled = false;
    const list = h("div", { class: "step-rows", role: "listbox", "aria-label": title });
    const cancel = (): void => {
      if (settled) return;
      settled = true;
      // The call holds the page's messages from here on, until the picker is closed.
      void run(() => api("POST", `${page.base}/picker/close`), null);
      setPicking(false);
    };
    const dialog = modal(null, h("div", null, h("div", { class: "step-title" }, title), list), [{ label: t("agent_cancel"), act: cancel }], true, cancel);
    step.rows.forEach((row, index) => {
      const choice = h(
        "button",
        { class: "step-row", role: "option" },
        h("span", { class: "step-label" }, [row.label, ...row.marks].join(" ")),
        row.detail ? h("span", { class: "step-detail" }, row.detail) : null,
      );
      choice.addEventListener("click", () => {
        if (settled) return;
        settled = true;
        dialog.close();
        dialog.remove();
        void run(() => api<Outcome>("POST", `${page.base}/picker/pick`, { token: step.token, row: index }), row.label, (outcome) => {
          if (!outcome.closed) follow(outcome, applied);
          // Grok Build redraws its box a moment after a pick: read again then.
          if (outcome.done && (kind === "grok" || kind === "agy")) window.setTimeout(() => void read(), outcome.settings ? 1500 : 0);
        });
        setPicking(false);
      });
      list.appendChild(choice);
    });
    dialog.showModal();
  }

  /** Claude Code takes Bypass permissions only at start: it can be ended and started again on this conversation. */
  function offerRestart(bypass: Bypass): void {
    if (bypass.needsStart || !bypass.command) {
      modal(null, h("p", null, t("agent_bypass_needs_start")), [{ label: t("agent_ok"), primary: true }]).showModal();
      return;
    }
    const options = bypass.options ?? {};
    modal(
      t("agent_bypass_restart_title"),
      h("p", { class: "pre" }, t("agent_bypass_restart_body", page.hostName(), bypass.command)),
      [
        { label: t("agent_cancel") },
        {
          label: t("agent_restart"),
          danger: true,
          act: () =>
            void run(() => api("POST", `${page.base}/restart`, options), null, () => {
              note({ ...(settings ?? {}), mode: "bypassPermissions" });
              void read(12);
            }),
        },
      ],
    ).showModal();
  }

  // ---- The menu ----

  function closeMenu(): void {
    menu?.remove();
    menu = null;
    button.setAttribute("aria-expanded", "false");
  }

  interface Entry {
    title: string;
    detail?: string | null;
    value?: string | null;
    checked?: boolean;
    disabled?: boolean;
    more?: boolean;
    act: () => void;
  }

  function item(entry: Entry): HTMLElement {
    const row = h(
      "button",
      { class: "menu-item", role: entry.checked === undefined ? "menuitem" : "menuitemradio", disabled: entry.disabled ?? false },
      h(
        "span",
        { class: "menu-text" },
        h("span", { class: "menu-title" }, entry.title),
        entry.detail ? h("span", { class: "menu-detail" }, entry.detail) : null,
      ),
      entry.value ? h("span", { class: "menu-value" }, entry.value) : null,
      entry.checked ? h("span", { class: "menu-check", "aria-hidden": "true" }, "✓") : null,
      entry.more ? h("span", { class: "menu-more", "aria-hidden": "true" }, "›") : null,
    );
    if (entry.checked !== undefined) row.setAttribute("aria-checked", String(entry.checked));
    row.addEventListener("click", (event) => {
      event.stopPropagation();
      entry.act();
    });
    return row;
  }

  function fill(entries: (Entry | "divider")[], back?: () => void): void {
    if (!menu) return;
    const panel = menu.querySelector(".menu-panel")!;
    panel.replaceChildren(
      ...(back ? [item({ title: t("agent_back"), act: back })] : []),
      ...entries.map((entry) => (entry === "divider" ? h("div", { class: "menu-divider", role: "separator" }) : item(entry))),
    );
    panel.querySelector<HTMLButtonElement>(".menu-item:not(:disabled)")?.focus();
    if (back) panel.firstElementChild?.classList.add("menu-back");
  }

  function openMenu(): void {
    if (menu) return closeMenu();
    const panel = h("div", { class: "menu-panel", role: "menu", "aria-label": t("agent_more") });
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
    const bar = button.getBoundingClientRect();
    panel.style.top = `${Math.round(bar.bottom + 6)}px`;
    panel.style.right = `${Math.max(8, Math.round(window.innerWidth - bar.right))}px`;
    showMain();
    const live = page.live();
    // What the agent's screen shows now: the mode is there, not in the log.
    if (runningAgent(live) && !blockedStatus(live)) void read().then(() => menu && showMain(true));
    else if (!runningAgent(live) && !startChoices) void loadStartChoices();
  }

  async function loadStartChoices(): Promise<void> {
    try {
      const found = await api<{ choices: StartChoices }>("GET", path("hosts", page.hostId, "agents", kind, "choices"));
      startChoices = found.choices;
      if (menu) showMain(true);
    } catch {
      // The menu stays as it is: Continue starts the agent with its own settings.
    }
  }

  /** The menu's first page; [refresh] keeps a submenu that is open. */
  let submenu: (() => void) | null = null;
  function showMain(refresh = false): void {
    if (refresh && submenu) return submenu();
    submenu = null;
    const live = page.live();
    const entries: (Entry | "divider")[] = [];
    if (page.find.can()) {
      entries.push({
        title: t("agent_find"),
        act: () => {
          closeMenu();
          page.find.start();
        },
      });
    }
    // The settings: the running session's, or those Continue starts it with.
    const settingsStart = entries.length;
    if (runningAgent(live)) {
      const idle = idleStatus(live);
      const blocked = blockedStatus(live);
      if (kind === "claude") {
        entries.push(
          { title: t("agent_permissions"), value: shownMode() ? modeTitle(shownMode()) : null, more: true, act: () => showLiveChoices("mode") },
          { title: t("agent_model"), value: shownModelName(), more: true, act: () => showLiveChoices("model") },
          { title: t("agent_effort"), value: shownEffort() ? effortTitle(shownEffort()) : null, more: true, act: () => showLiveChoices("effort") },
        );
      } else if (kind === "codex") {
        const now = [shownModelName(), shownEffort() ? effortTitle(shownEffort()) : null].filter(Boolean).join(" · ");
        entries.push(
          { title: t("agent_permissions"), value: shownMode() ? modeTitle(shownMode()) : null, more: true, act: () => showLiveChoices("mode") },
          { title: t("agent_codex_model_effort"), detail: idle ? now || null : t("agent_codex_switch_idle_only"), disabled: !idle, act: () => void openPicker("model") },
          { title: t("agent_mode_plan"), checked: Boolean(settings?.plan), disabled: blocked, act: () => setCodexPlan(!settings?.plan) },
        );
      } else {
        const waiting = t("agent_live_switch_idle_only", name);
        const effortNow = settings?.effort ? effortTitle(settings.effort) : null;
        const now = [settings?.model ?? null, effortNow].filter(Boolean).join(" · ");
        entries.push(
          { title: t("agent_permissions"), value: settings?.mode ? modeTitle(settings.mode) : null, more: true, act: () => showLiveChoices("mode") },
          { title: t("agent_codex_model_effort"), detail: idle ? now || null : waiting, disabled: !idle, act: () => openLivePicker("model") },
          { title: t("agent_effort"), detail: idle ? effortNow : waiting, disabled: !idle, act: () => openLivePicker("effort") },
        );
      }
    } else if (live && (live.herdr === "running" || live.herdr === "stopped")) {
      // How Continue starts the agent.
      const kept = savedOptions(page.hostId, kind);
      const models = startChoices?.models ?? [];
      entries.push({ title: t("agent_permissions"), value: modeTitle(kept.mode), more: true, act: () => showStartChoices("mode") });
      if (models.length > 0) entries.push({ title: t("agent_model"), value: modelTitle(kept.model, kind, models), more: true, act: () => showStartChoices("model") });
      entries.push({ title: t("agent_effort"), value: effortTitle(kept.effort), more: true, act: () => showStartChoices("effort") });
    }
    if (settingsStart > 0 && entries.length > settingsStart) entries.splice(settingsStart, 0, "divider");
    if (entries.length === 0) {
      closeMenu();
      return;
    }
    fill(entries);
  }

  /** The choices of one of the running session's settings, the one it runs checked. */
  function showLiveChoices(what: "mode" | "model" | "effort"): void {
    submenu = () => showLiveChoices(what);
    const live = page.live();
    const idle = idleStatus(live);
    const blocked = blockedStatus(live);
    const entries: Entry[] = [];
    if (kind === "claude") {
      // The mode changes unless Claude Code waits at a question; the model and
      // effort only while it waits for a message: their pickers open over its box.
      const enabled = what === "mode" ? !blocked : idle;
      const waiting = t("agent_switch_idle_only");
      const values = what === "mode" ? choices.modes ?? [] : what === "model" ? choices.models ?? [] : choices.efforts ?? [];
      const current = what === "mode" ? shownMode() : what === "model" ? shownModelAlias() : shownEffort();
      for (const value of values) {
        entries.push({
          title: what === "mode" ? modeTitle(value) : what === "model" ? modelTitle(value, kind) : effortTitle(value),
          detail: !enabled ? waiting : what === "mode" ? modeDetail(value, kind) : null,
          checked: value === current,
          disabled: !enabled,
          act: () => (what === "mode" ? switchClaudeMode(value) : what === "model" ? switchClaudeModel(value) : switchClaudeEffort(value)),
        });
      }
    } else if (kind === "codex") {
      // Codex's presets change only while it waits for a message: its picker opens over its box.
      const waiting = t("agent_codex_switch_idle_only");
      for (const preset of choices.modes ?? []) {
        entries.push({
          title: modeTitle(preset),
          detail: idle ? modeDetail(preset, kind) : waiting,
          checked: preset === shownMode(),
          disabled: !idle,
          act: () => switchCodexPreset(preset),
        });
      }
    } else {
      // Grok Build's box, and its mode on it, stay while it works; the
      // Antigravity CLI's footer then shows its progress instead.
      const enabled = kind === "grok" ? !blocked : idle;
      const waiting = t("agent_live_switch_idle_only", name);
      for (const mode of choices.modes ?? []) {
        entries.push({
          title: modeTitle(mode),
          detail: enabled ? modeDetail(mode, kind) : waiting,
          checked: mode === settings?.mode,
          disabled: !enabled,
          act: () => switchLiveMode(mode),
        });
      }
    }
    fill(entries, () => showMain());
  }

  /** What Continue starts the agent with, as the New session form keeps it. */
  function showStartChoices(what: "mode" | "model" | "effort"): void {
    submenu = () => showStartChoices(what);
    const kept = savedOptions(page.hostId, kind);
    const offered = startChoices ?? { modes: [], models: [], efforts: {} };
    const models: ModelChoice[] = offered.models;
    const pick = (value: string | null): void => {
      const next: StartOptions = { ...kept, [what]: value };
      // A model takes its own efforts.
      if (what === "model") {
        const efforts = offered.efforts[value ?? ""] ?? offered.efforts[""] ?? [];
        if (next.effort && !efforts.includes(next.effort)) next.effort = null;
      }
      saveOptions(page.hostId, kind, next);
      closeMenu();
      page.changed();
    };
    const values: string[] =
      what === "mode" ? offered.modes : what === "model" ? models.map((model) => model.id) : offered.efforts[kept.model ?? ""] ?? offered.efforts[""] ?? [];
    const current = kept[what] ?? null;
    const entries: Entry[] = [null, ...values].map((value) => ({
      title: what === "mode" ? modeTitle(value) : what === "model" ? modelTitle(value, kind, models) : effortTitle(value),
      detail: what === "mode" ? modeDetail(value, kind) : what === "model" ? modelDetail(value, kind, models) : value ? null : modeDetail(null, kind),
      checked: value === current,
      act: () => pick(value),
    }));
    fill(entries, () => showMain());
  }

  button.addEventListener("click", (event) => {
    event.stopPropagation();
    if (switching) return;
    openMenu();
  });

  /** More shows while it has something: Find, the running session's settings, or Continue's. */
  function showButton(): void {
    const live = page.live();
    button.hidden = !(page.find.can() || runningAgent(live) || live?.herdr === "running" || live?.herdr === "stopped");
  }

  return {
    button,
    subtitle,
    liveChanged(previous, next) {
      const running = runningAgent(next);
      showButton();
      if (!running) {
        readAgent = null;
        return;
      }
      // The agent came up (opened, continued, restarted), or a turn ended: its screen says what it runs.
      const cameUp = readAgent !== next.agent;
      const ended = previous?.status === "working" && next.status !== "working";
      const readable = kind === "claude" ? !blockedStatus(next) : idleStatus(next);
      if ((cameUp || ended) && readable && !switching && !picking) {
        readAgent = next.agent ?? null;
        void read(cameUp ? 6 : 1);
      }
      if (menu && !switching) showMain(true);
    },
    headChanged() {
      showButton();
      // An answer since the switch: the log names what it ran at.
      if (switchedRun !== null && switchedRun !== answerKey(page.head())) {
        switchedRun = null;
        switchedModel = null;
        switchedEffort = null;
      }
    },
    close() {
      closeMenu();
      document.querySelectorAll("dialog.sheet").forEach((dialog) => dialog.remove());
    },
  };
}
