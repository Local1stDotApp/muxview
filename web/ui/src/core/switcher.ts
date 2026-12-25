// Switching a running session's permissions, model, effort and Ultracode from
// the page, with the agent's own keys and pickers, as the apps do. The menu
// under More offers what the agent can switch: Claude Code's modes, models,
// efforts and Ultracode; Codex's presets, its own /model picker and Plan mode;
// Grok Build's and the Antigravity CLI's modes and their own /model and
// /effort pickers, whose steps show in the agent's words. Before Continue, the
// same menu sets what the agent starts with.
//
// This is the logic; the page draws the menu and the dialogs from its state.

import { ApiError, api, path } from "./api";
import type { Live, Runs } from "./api";
import { ltr, t } from "./l10n";
import { agentName, effortTitle, modeDetail, modeTitle, modelDetail, modelTitle, savedOptions, saveOptions } from "./options";
import type { ModelChoice, StartChoices, StartOptions } from "./options";
import { toast } from "./toast";

export interface StepRow { label: string; detail: string | null; marks: string[] }
export interface PickerStep { token: number; title?: string; choice?: "model" | "window" | "effort"; rows: StepRow[] }
export interface Question { title: string; message: string; choices: { key: string; label: string }[] }
interface Bypass { command?: string; options?: StartOptions; needsStart?: boolean }
interface Outcome {
  done?: boolean;
  closed?: boolean;
  /** What Claude Code's picker said the model runs at. */
  effort?: string | null;
  /** What Ultracode was switched to. */
  ultracode?: boolean;
  question?: Question;
  step?: PickerStep;
  bypass?: Bypass;
}

export interface SwitchPage {
  /** The session's API path. */
  base: string;
  /** The page's stream, which holds what it knows of the session. */
  stream(): string | null;
  hostId: string;
  kind: string;
  hostName(): string;
  live(): Live | null;
  /** What the session runs, as the server last saw it. */
  runs(): Runs | null;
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

/** One row of the More menu. */
export interface MenuEntry {
  title: string;
  detail?: string | null;
  value?: string | null;
  checked?: boolean;
  disabled?: boolean;
  /** Opens a page of its own. */
  more?: boolean;
  /** Keeps the menu open: it shows another page. */
  stays?: boolean;
  /** The Back row of a page of its own. */
  back?: boolean;
  act: () => void;
}

/** A dialog the switch needs answered, for the page to draw. */
export type SwitchDialog =
  | { kind: "question"; question: Question; answer(index: number): void }
  | { kind: "step"; title: string; step: PickerStep; pick(index: number): void; cancel(): void }
  | { kind: "saves"; title: string; message: string; go(): void; cancel(): void }
  | { kind: "bypass"; message: string; restart(): void; cancel(): void }
  | { kind: "needsStart"; message: string; close(): void };

export interface SwitchState {
  /** More shows while it has something: Find, the running session's settings, or Continue's. */
  showsButton: boolean;
  switching: boolean;
  menuOpen: boolean;
  /** The menu's rows, a Back row first on a page of its own. */
  menu: (MenuEntry | "divider")[];
  dialog: SwitchDialog | null;
}

const idleStatus = (live: Live | null): boolean => live?.status === "idle" || live?.status === "done";
const blockedStatus = (live: Live | null): boolean => live?.status === "blocked";
const runningAgent = (live: Live | null): boolean => live?.herdr === "running" && Boolean(live.agent);

export interface Switcher {
  state(): SwitchState;
  subscribe(listener: () => void): () => void;
  /** More was tapped: the menu opens (or closes). */
  toggleMenu(open?: boolean): void;
  /** The line under the title: the model, effort and mode. */
  subtitle(): string | null;
  /** The agent, what the session runs, or whether Find can show, changed. */
  pageChanged(): void;
  close(): void;
}

export function createSwitcher(page: SwitchPage): Switcher {
  const kind = page.kind;
  const name = agentName(kind);
  const listeners = new Set<() => void>();
  let closed = false;
  let menuOpen = false;
  let dialog: SwitchDialog | null = null;
  let showsButton = false;
  let shown: SwitchState = { showsButton: false, switching: false, menuOpen: false, menu: [], dialog: null };

  // Grok Build and the Antigravity CLI: the files the person agreed the agent saves in.
  const savesAgreed = new Set<string>();
  let choices: { modes?: string[]; models?: string[]; efforts?: string[]; ultracode?: boolean } = {};
  /** Why the choices could not be read. */
  let choicesProblem: string | null = null;
  let startChoices: StartChoices | null = null;
  let switching = false;
  let picking = false;
  /** The page of the menu that shows: null for the first. */
  let submenu: (() => (MenuEntry | "divider")[]) | null = null;

  function publish(): void {
    if (closed) return;
    const menu = menuOpen ? entries() : [];
    // Nothing to offer: no menu.
    if (menuOpen && menu.length === 0) {
      menuOpen = false;
      submenu = null;
    }
    shown = { showsButton, switching, menuOpen, menu, dialog };
    listeners.forEach((listener) => listener());
  }

  function subtitle(): string | null {
    const runs = page.runs();
    if (!runs) return null;
    const parts = [runs.model, runs.effort ? t("agent_effort_value", effortTitle(runs.effort)) : null, runs.ultracode ? t("agent_ultracode") : null];
    // Codex shows Plan mode before its permissions.
    if (runs.plan) parts.push(t("agent_mode_plan"));
    if (runs.mode) parts.push(modeTitle(runs.mode));
    const line = parts.filter((part): part is string => Boolean(part)).join(" · ");
    return line || null;
  }

  // ---- The words for a switch that did not go through ----

  function failure(error: unknown, choice: string | null): string {
    const code = error instanceof ApiError ? error.code : undefined;
    const words = error instanceof Error ? error.message : String(error);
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
        case "agent_blocked": return t("agent_switch_blocked");
        // Only a restart needs it at rest, with nothing in the background.
        case "agent_busy": return t("agent_switch_when_idle");
        case "input_not_empty": return t("agent_switch_box_not_empty");
      }
    }
    return words;
  }

  // ---- Running a switch ----

  function setSwitching(on: boolean): void {
    switching = on;
    page.holding(on || picking);
    publish();
  }

  function setPicking(on: boolean): void {
    picking = on;
    page.holding(switching || on);
  }

  function showDialog(next: SwitchDialog | null): void {
    dialog = next;
    publish();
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

  /** Switches `what` to `value`; `title` names it if the agent's menu doesn't have it. */
  async function switchTo(what: "mode" | "model" | "effort" | "ultracode" | "plan", value: string, title: string): Promise<void> {
    await run(() => api<Outcome>("POST", `${page.base}/switch`, { what, value, stream: page.stream() }), title, follow);
  }

  /** Goes on from a switch: Claude Code's question, or a picker's next step. What it set comes with the session's next look. */
  function follow(outcome: Outcome): void {
    if (outcome.question) askQuestion(outcome.question, { effort: outcome.effort ?? null, ultracode: outcome.ultracode });
    else if (outcome.step) showStep(outcome.step);
    else if (outcome.bypass) offerRestart(outcome.bypass);
  }

  async function openPicker(choice: "model" | "effort"): Promise<void> {
    await run(() => api<Outcome>("POST", `${page.base}/picker`, { choice }), null, follow);
  }

  // Grok Build and the Antigravity CLI save some switches as their defaults, as at the desk: asked once a file.
  function confirmSaves(file: string | null | undefined, keys: string, go: () => void): void {
    if (!file || savesAgreed.has(file)) return go();
    closeMenu();
    showDialog({
      kind: "saves",
      title: t("agent_switch_saves_title", name),
      message: t("agent_switch_saves_message", name, ltr(file), page.hostName(), keys),
      go: () => {
        showDialog(null);
        savesAgreed.add(file);
        go();
      },
      cancel: () => showDialog(null),
    });
  }

  function switchLiveMode(mode: string): void {
    confirmSaves(page.runs()?.saves?.modes[mode], "Shift+Tab", () => void switchTo("mode", mode, modeTitle(mode)));
  }

  function openLivePicker(choice: "model" | "effort"): void {
    confirmSaves(page.runs()?.saves?.picker, choice === "effort" ? "/effort" : "/model", () => void openPicker(choice));
  }

  // ---- Dialogs ----

  /**
   * Claude Code's own question before a switch ("Switch model?"), with its own
   * answers in its order; the first goes ahead, and the session then runs at
   * [picked]. Claude Code waits on it, so it must be answered, and the page's
   * messages wait too.
   */
  function askQuestion(question: Question, picked: Pick<Outcome, "effort" | "ultracode">): void {
    setPicking(true);
    showDialog({
      kind: "question",
      question,
      answer: (index) => {
        const choice = question.choices[index];
        if (!choice) return;
        showDialog(null);
        void answer(choice.key, index === 0 ? picked : { effort: null });
      },
    });
  }

  async function answer(key: string, picked: Pick<Outcome, "effort" | "ultracode">): Promise<void> {
    const call = run(() => api("POST", `${page.base}/answer`, { key, ...picked }), null);
    setPicking(false);
    await call;
  }

  /** One step of the agent's own picker, its rows in its words; Cancel closes the picker there too. */
  function showStep(step: PickerStep): void {
    setPicking(true);
    const title = step.title ?? (step.choice === "window" ? t("agent_context_window") : step.choice === "effort" ? t("agent_effort") : t("agent_model"));
    let settled = false;
    showDialog({
      kind: "step",
      title,
      step,
      cancel: () => {
        if (settled) return;
        settled = true;
        showDialog(null);
        // The call holds the page's messages from here on, until the picker is closed.
        void run(() => api("POST", `${page.base}/picker/close`), null);
        setPicking(false);
      },
      pick: (index) => {
        const row = step.rows[index];
        if (settled || !row) return;
        settled = true;
        showDialog(null);
        void run(() => api<Outcome>("POST", `${page.base}/picker/pick`, { token: step.token, row: index }), row.label, follow);
        setPicking(false);
      },
    });
  }

  /** Claude Code takes Bypass permissions only at start: it can be ended and started again on this conversation. */
  function offerRestart(bypass: Bypass): void {
    if (bypass.needsStart || !bypass.command) {
      showDialog({ kind: "needsStart", message: t("agent_bypass_needs_start"), close: () => showDialog(null) });
      return;
    }
    const options = bypass.options ?? {};
    showDialog({
      kind: "bypass",
      message: t("agent_bypass_restart_body", page.hostName(), bypass.command),
      cancel: () => showDialog(null),
      restart: () => {
        showDialog(null);
        void run(() => api("POST", `${page.base}/restart`, options), null);
      },
    });
  }

  // ---- The menu ----

  function closeMenu(): void {
    if (!menuOpen) return;
    menuOpen = false;
    submenu = null;
    publish();
  }

  function openMenu(): void {
    if (switching) return;
    menuOpen = true;
    submenu = null;
    publish();
    if (runningAgent(page.live())) void loadChoices();
    else if (!startChoices) void loadStartChoices();
  }

  /** What can be switched; asking also has the server look at the agent's screen, where the desk may have switched it. */
  async function loadChoices(): Promise<void> {
    choicesProblem = null;
    try {
      choices = (await api<{ choices: typeof choices }>("GET", `${page.base}/settings`)).choices;
    } catch (error) {
      choicesProblem = failure(error, null);
    }
    publish();
  }

  async function loadStartChoices(): Promise<void> {
    try {
      const found = await api<{ choices: StartChoices }>("GET", path("hosts", page.hostId, "agents", kind, "choices"));
      startChoices = found.choices;
      publish();
    } catch {
      // The menu stays as it is: Continue starts the agent with its own settings.
    }
  }

  function go(next: (() => (MenuEntry | "divider")[]) | null): void {
    submenu = next;
    publish();
  }

  function back(): MenuEntry {
    return { title: t("agent_back"), stays: true, back: true, act: () => go(null) };
  }

  function entries(): (MenuEntry | "divider")[] {
    if (submenu) return submenu();
    const live = page.live();
    const list: (MenuEntry | "divider")[] = [];
    if (page.find.can()) {
      list.push({
        title: t("agent_find"),
        act: () => {
          closeMenu();
          page.find.start();
        },
      });
    }
    // The settings: the running session's, or those Continue starts it with.
    const settingsStart = list.length;
    const runs = page.runs();
    if (runningAgent(live)) {
      const idle = idleStatus(live);
      const blocked = blockedStatus(live);
      const modeNow = runs?.mode ? modeTitle(runs.mode) : null;
      const effortNow = runs?.effort ? effortTitle(runs.effort) : null;
      const now = [runs?.model, effortNow].filter(Boolean).join(" · ");
      if (kind === "claude") {
        const effortAndUltracode = [effortNow, runs?.ultracode ? t("agent_ultracode") : null].filter(Boolean).join(" · ");
        list.push(
          { title: t("agent_permissions"), value: modeNow, more: true, stays: true, act: () => go(() => liveChoices("mode")) },
          { title: t("agent_model"), value: runs?.model, more: true, stays: true, act: () => go(() => liveChoices("model")) },
          { title: t("agent_effort"), value: effortAndUltracode || null, more: true, stays: true, act: () => go(() => liveChoices("effort")) },
        );
      } else if (kind === "codex") {
        const plan = Boolean(runs?.plan);
        list.push(
          { title: t("agent_permissions"), value: modeNow, more: true, stays: true, act: () => go(() => liveChoices("mode")) },
          { title: t("agent_codex_model_effort"), detail: idle ? now || null : t("agent_codex_switch_idle_only"), disabled: !idle, act: () => void openPicker("model") },
          { title: t("agent_mode_plan"), checked: plan, disabled: blocked, act: () => void switchTo("plan", plan ? "off" : "on", t("agent_mode_plan")) },
        );
      } else {
        const waiting = t("agent_live_switch_idle_only", name);
        list.push(
          { title: t("agent_permissions"), value: modeNow, more: true, stays: true, act: () => go(() => liveChoices("mode")) },
          { title: t("agent_codex_model_effort"), detail: idle ? now || null : waiting, disabled: !idle, act: () => openLivePicker("model") },
          { title: t("agent_effort"), detail: idle ? effortNow : waiting, disabled: !idle, act: () => openLivePicker("effort") },
        );
      }
    } else if (live && (live.herdr === "running" || live.herdr === "stopped")) {
      // How Continue starts the agent.
      const kept = savedOptions(page.hostId, kind);
      const models = startChoices?.models ?? [];
      list.push({ title: t("agent_permissions"), value: modeTitle(kept.mode), more: true, stays: true, act: () => go(() => startChoicesPage("mode")) });
      if (models.length > 0) list.push({ title: t("agent_model"), value: modelTitle(kept.model, kind, models), more: true, stays: true, act: () => go(() => startChoicesPage("model")) });
      list.push({ title: t("agent_effort"), value: effortTitle(kept.effort), more: true, stays: true, act: () => go(() => startChoicesPage("effort")) });
      if (startChoices?.ultracode) {
        const on = Boolean(kept.ultracode);
        list.push({
          title: t("agent_ultracode"),
          detail: t("agent_ultracode_detail"),
          checked: on,
          // The menu stays, and shows the tap in the row's check.
          stays: true,
          act: () => {
            saveOptions(page.hostId, kind, { ...kept, ultracode: !on });
            publish();
            page.changed();
          },
        });
      }
    }
    if (settingsStart > 0 && list.length > settingsStart) list.splice(settingsStart, 0, "divider");
    return list;
  }

  /** The choices of one of the running session's settings, the one it runs checked. */
  function liveChoices(what: "mode" | "model" | "effort"): (MenuEntry | "divider")[] {
    const live = page.live();
    const idle = idleStatus(live);
    const blocked = blockedStatus(live);
    const runs = page.runs();
    const list: (MenuEntry | "divider")[] = [back()];
    if (kind === "claude") {
      // Claude Code takes each of them while it works too, but not while it
      // waits at a question, which is in its box's place.
      const enabled = !blocked;
      const waiting = t("agent_switch_after_answer");
      const values = what === "mode" ? choices.modes ?? [] : what === "model" ? choices.models ?? [] : choices.efforts ?? [];
      const current = what === "mode" ? runs?.mode : what === "model" ? runs?.alias : runs?.effort;
      for (const value of values) {
        const title = what === "mode" ? modeTitle(value) : what === "model" ? modelTitle(value, kind) : effortTitle(value);
        list.push({
          title,
          detail: !enabled ? waiting : what === "mode" ? modeDetail(value, kind) : null,
          checked: value === current,
          disabled: !enabled,
          act: () => void switchTo(what, value, title),
        });
      }
      if (what === "effort" && choices.ultracode) {
        // No level: it goes with any of them, so it is set apart.
        const on = Boolean(runs?.ultracode);
        const title = t("agent_ultracode");
        list.push("divider", {
          title,
          detail: enabled ? t("agent_ultracode_detail") : waiting,
          checked: on,
          disabled: !enabled,
          act: () => void switchTo("ultracode", on ? "off" : "on", title),
        });
      }
    } else if (kind === "codex") {
      // Codex's presets change only while it waits for a message: its picker opens over its box.
      const waiting = t("agent_codex_switch_idle_only");
      for (const preset of choices.modes ?? []) {
        list.push({
          title: modeTitle(preset),
          detail: idle ? modeDetail(preset, kind) : waiting,
          checked: preset === runs?.mode,
          disabled: !idle,
          act: () => void switchTo("mode", preset, modeTitle(preset)),
        });
      }
    } else {
      // Grok Build's box, and its mode on it, stay while it works; the
      // Antigravity CLI's footer then shows its progress instead.
      const enabled = kind === "grok" ? !blocked : idle;
      const waiting = t("agent_live_switch_idle_only", name);
      for (const mode of choices.modes ?? []) {
        list.push({
          title: modeTitle(mode),
          detail: enabled ? modeDetail(mode, kind) : waiting,
          checked: mode === runs?.mode,
          disabled: !enabled,
          act: () => switchLiveMode(mode),
        });
      }
    }
    // Before the first answer, and where none came.
    if (list.length === 1) list.push({ title: choicesProblem ?? t("agent_loading"), disabled: true, act: () => {} });
    return list;
  }

  /** What Continue starts the agent with, as the New session form keeps it. */
  function startChoicesPage(what: "mode" | "model" | "effort"): (MenuEntry | "divider")[] {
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
    return [
      back(),
      ...[null, ...values].map((value) => ({
        title: what === "mode" ? modeTitle(value) : what === "model" ? modelTitle(value, kind, models) : effortTitle(value),
        detail: what === "mode" ? modeDetail(value, kind) : what === "model" ? modelDetail(value, kind, models) : value ? null : modeDetail(null, kind),
        checked: value === current,
        act: () => pick(value),
      })),
    ];
  }

  function updateButton(): void {
    const live = page.live();
    const next = page.find.can() || runningAgent(live) || live?.herdr === "running" || live?.herdr === "stopped";
    if (next !== showsButton) {
      showsButton = next;
      if (!next) menuOpen = false;
    }
  }

  return {
    state: () => shown,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    toggleMenu(open) {
      const next = open ?? !menuOpen;
      if (next === menuOpen) return;
      if (next) openMenu();
      else closeMenu();
    },
    subtitle,
    pageChanged() {
      updateButton();
      publish();
    },
    close() {
      closed = true;
      listeners.clear();
    },
  };
}
