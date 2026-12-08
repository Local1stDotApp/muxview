// Setup, as the apps' Setup tab: the agent's instructions, its documents
// (memory, rules, skills, subagents, commands), its model, permissions and
// plugins, and its settings file, each read from the host when its page
// opens. A picked value is written at once and a form on Save; the server
// reads the file again first, so only what the page changed is replaced.

import { api, ApiError, path } from "./api";
import { busy, h, modal } from "./dom";
import { ltr, t, tn } from "./l10n";
import { leave, previousRoute } from "./nav";
import { agentName, modeDetail, modeTitle, modelDetail, modelTitle, unsetDetail } from "./options";
import type { ModelChoice } from "./options";
import { homeTabs, problem, spinnerRow, topBar } from "./views";
import type { View } from "./views";

interface CodexValue { value: string | null; editable: boolean; known: string[] }

interface Setup {
  home: { kind: string; name: string; path: string; installed: boolean };
  host: string;
  canStart: boolean;
  speaker: string;
  folderShown: string;
  counts: Record<string, number>;
  syncedSkills: number;
  instructions: { path: string; shown: string };
  settingsFile: { name: string; path: string };
  claude: { model: string | null; mode: string | null; models: (string | null)[] } | null;
  plugins: { key: string; name: string; marketplace: string | null; enabled: boolean }[];
  codexPlugins: { name: string; title: string; summary: string | null; version: string | null; marketplace: string }[];
  codex: { model: string | null; approval_policy: CodexValue | null; sandbox_mode: CodexValue | null } | null;
  models: ModelChoice[];
}

interface Doc {
  path: string;
  shown: string;
  item: string;
  name: string;
  description: string | null;
  excerpt: string | null;
  readOnly: boolean;
  group: string | null;
}

interface Documents { items: Doc[]; projects: Record<string, string>; host: string; newShown: string | null }

/** One agent on one host, and the addresses of its Setup pages and calls. */
class Place {
  constructor(readonly hostId: string, readonly kind: string) {}

  get key(): string {
    return `${this.hostId}/${this.kind}`;
  }

  get sessions(): string {
    return `#/h/${encodeURIComponent(this.hostId)}/${encodeURIComponent(this.kind)}`;
  }

  href(...parts: string[]): string {
    return [this.sessions, "setup", ...parts.map(encodeURIComponent)].join("/");
  }

  file(filePath: string): string {
    return `${this.href("file")}?path=${encodeURIComponent(filePath)}`;
  }

  document(doc: string, docPath?: string): string {
    return this.href("document", doc) + (docPath ? `?path=${encodeURIComponent(docPath)}` : "");
  }

  api(...parts: string[]): string {
    return path("hosts", this.hostId, "agents", this.kind, ...parts);
  }
}

// What the last pages read: a page opened from the one before shows at once.
let lastSetup: { key: string; setup: Setup } | null = null;
let lastDocuments: { key: string; documents: Documents } | null = null;

async function readSetup(at: Place): Promise<Setup> {
  const setup = await api<Setup>("GET", at.api("setup"));
  lastSetup = { key: at.key, setup };
  return setup;
}

function keptSetup(at: Place): Setup | null {
  return lastSetup?.key === at.key ? lastSetup.setup : null;
}

async function readDocuments(at: Place, doc: string): Promise<Documents> {
  const documents = await api<Documents>("GET", at.api("documents", doc));
  lastDocuments = { key: `${at.key}/${doc}`, documents };
  return documents;
}

function keptDocuments(at: Place, doc: string): Documents | null {
  return lastDocuments?.key === `${at.key}/${doc}` ? lastDocuments.documents : null;
}

/** The Setup page for the address after `#/h/{host}/{kind}/setup`; the tab itself for one this agent doesn't have. */
export function setupRoute(hostId: string, kind: string, rest: string[], words: URLSearchParams): View {
  const at = new Place(hostId, kind);
  const [page, arg] = rest;
  const filePath = words.get("path");
  if (page === "documents" && arg) return documentsView(at, arg);
  if (page === "document" && arg) return documentView(at, arg, filePath);
  if (page === "file" && filePath) return fileView(at, filePath);
  if (page === "model" && (kind === "claude" || kind === "codex")) return modelView(at);
  if (page === "codex" && kind === "codex" && (arg === "approval_policy" || arg === "sandbox_mode")) return codexView(at, arg);
  if (page === "permissions" && kind === "claude") return permissionsView(at);
  if (page === "plugins" && (kind === "claude" || kind === "codex")) return pluginsView(at);
  return setupView(at);
}

// ---- Pieces ----

const message = (error: unknown): string => (error instanceof Error ? error.message : String(error));

function section(title: string): HTMLElement {
  return h("h3", { class: "section-title" }, title);
}

function rows(...children: (HTMLElement | null | false)[]): HTMLElement {
  return h("div", { class: "row-group" }, ...children);
}

function footnote(text: string, bad = false): HTMLElement {
  return h("p", { class: bad ? "footnote bad" : "footnote" }, text);
}

function lockIcon(): SVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("class", "nav-lock");
  svg.setAttribute("aria-hidden", "true");
  const shape = document.createElementNS(ns, "path");
  shape.setAttribute("d", "M5 7V5a3 3 0 0 1 6 0v2h.5A1.5 1.5 0 0 1 13 8.5v5a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 13.5v-5A1.5 1.5 0 0 1 4.5 7H5Zm1.5 0h3V5a1.5 1.5 0 0 0-3 0v2Z");
  shape.setAttribute("fill", "currentColor");
  svg.appendChild(shape);
  return svg;
}

/** A row that opens another page, with its value at the end, as the apps' rows. */
function navRow(title: string, value: string | null | undefined, href: string, detail?: string | null, locked = false): HTMLElement {
  return h(
    "a",
    { class: "nav-row", href },
    locked ? lockIcon() : null,
    h("span", { class: "nav-text" }, h("span", { class: "nav-title" }, title), detail ? h("span", { class: "nav-detail" }, detail) : null),
    value ? h("span", { class: "nav-value" }, value) : null,
    h("span", { class: "nav-more", "aria-hidden": "true" }, "›"),
  );
}

/** What went wrong, with a way to ask again: the apps pull the list down. */
function failed(error: unknown, retry: () => void): HTMLElement {
  const again = h("button", { type: "button" }, t("agent_web_try_again"));
  again.addEventListener("click", retry);
  return h("div", { class: "failed" }, problem(error), again);
}

/**
 * A page's bar with its own Back, which becomes Discard while the page holds
 * changes, as in the apps; [onDiscard] is what Discard does.
 */
function formBar(title: string, back: string, trailing: HTMLElement | null, onDiscard: () => void): { bar: HTMLElement; dirty(on: boolean): void } {
  const bar = topBar(title, back, null, trailing);
  const backLink = bar.querySelector(".back") as HTMLElement;
  const discard = h("button", { class: "bar-discard", type: "button" }, t("agent_discard"));
  discard.addEventListener("click", onDiscard);
  return {
    bar,
    dirty(on: boolean): void {
      if (on && backLink.isConnected) backLink.replaceWith(discard);
      else if (!on && discard.isConnected) discard.replaceWith(backLink);
    },
  };
}

function setTitle(bar: HTMLElement, title: string): void {
  const el = bar.querySelector(".title");
  if (el) el.textContent = title;
}

/**
 * Shows what a page reads: the kept copy at once, if [kept] has one, then
 * the host's when [refresh] asks for it, with Try Again when reading fails.
 */
function showRead<T>(body: HTMLElement, kept: T | null, read: () => Promise<T>, render: (value: T) => void, isClosed: () => boolean, refresh = true): void {
  let shown = false;
  const load = (): void => {
    void read().then(
      (value) => {
        if (isClosed()) return;
        shown = true;
        render(value);
      },
      (error) => {
        if (isClosed()) return;
        // A refresh that fails keeps what is shown, with the reason over it.
        if (shown) body.prepend(footnote(message(error), true));
        else body.replaceChildren(failed(error, () => {
          body.replaceChildren(spinnerRow(t("agent_loading")));
          load();
        }));
      },
    );
  };
  if (kept) {
    shown = true;
    render(kept);
    if (!refresh) return;
  } else {
    body.replaceChildren(spinnerRow(t("agent_loading")));
  }
  load();
}

// ---- The Setup tab ----

const codexWords: Record<string, string> = {
  "on-request": "agent_codex_on_request",
  never: "agent_codex_never",
  "read-only": "agent_codex_read_only",
  "workspace-write": "agent_codex_workspace_write",
  "danger-full-access": "agent_codex_danger_full_access",
};

function codexTitle(value: string | null, known: string[]): string {
  if (!value) return t("agent_mode_unset");
  return known.includes(value) && codexWords[value] ? t(codexWords[value]) : value;
}

function codexDetail(value: string | null, known: string[]): string | null {
  if (!value) return unsetDetail("codex");
  return known.includes(value) && codexWords[value] ? t(`${codexWords[value]}_detail`) : null;
}

function setupView(at: Place): View {
  const newSession = h("a", { class: "bar-action button-link", href: `${at.sessions}/new`, hidden: true }, t("agent_new_session"));
  const bar = topBar(agentName(at.kind), "#/", null, newSession);
  const body = h("div", { class: "setup" });
  const el = h("div", null, bar, h("main", { class: "page" }, homeTabs(at.hostId, at.kind, "setup"), body));
  let closed = false;
  const render = (setup: Setup): void => {
    newSession.hidden = !setup.canStart;
    body.replaceChildren(...setupRows(at, setup));
  };
  // Shown at once from the last read, and read again: a change made at the desk shows too.
  showRead(body, keptSetup(at), () => readSetup(at), render, () => closed);
  return { el, close: () => void (closed = true) };
}

function setupRows(at: Place, setup: Setup): HTMLElement[] {
  const kind = at.kind;
  const count = (doc: string): number => (setup.counts[doc] ?? 0) + (doc === "skill" ? setup.syncedSkills : 0);
  const documents = (doc: string, title: string, value: string): HTMLElement => navRow(title, value, at.href("documents", doc));
  const notes = (): HTMLElement => documents("memory", t("agent_memory"), tn("agent_notes_count", count("memory")));
  const out: HTMLElement[] = [];

  const instructions: HTMLElement[] = [navRow(t("agent_global_instructions"), ltr(setup.instructions.shown), at.file(setup.instructions.path))];
  if (kind === "claude") instructions.push(notes());
  // Codex writes memories only where the feature is on; the row shows once there are some.
  if (kind === "codex" && count("memory") > 0) instructions.push(notes());
  // Grok Build reads rules as Claude Code does; the row shows once there are some.
  if ((kind === "claude" || kind === "grok") && count("rule") > 0) instructions.push(documents("rule", t("agent_rules"), String(count("rule"))));
  out.push(section(t("agent_instructions")), rows(...instructions));

  const extend: HTMLElement[] = [documents("skill", t("agent_skills"), String(count("skill")))];
  if (kind === "claude" || (kind === "grok" && count("subagent") > 0)) extend.push(documents("subagent", t("agent_subagents"), String(count("subagent"))));
  // Commands became skills; the row shows while there are some.
  if (kind === "claude" && count("command") > 0) extend.push(documents("command", t("agent_commands"), String(count("command"))));
  if (kind === "claude" && setup.plugins.length > 0) extend.push(navRow(t("agent_plugins"), String(setup.plugins.length), at.href("plugins")));
  if (kind === "codex" && setup.codexPlugins.length > 0) extend.push(navRow(t("agent_plugins"), String(setup.codexPlugins.length), at.href("plugins")));
  out.push(section(t("agent_extend")), rows(...extend));

  // Grok's and the Antigravity CLI's settings are their files as they are: no forms for them.
  const settings: HTMLElement[] = [];
  if (kind === "claude") {
    settings.push(navRow(t("agent_model"), modelTitle(setup.claude?.model, kind), at.href("model")));
    settings.push(navRow(t("agent_permissions"), modeTitle(setup.claude?.mode), at.href("permissions")));
  } else if (kind === "codex") {
    settings.push(navRow(t("agent_model"), modelTitle(setup.codex?.model, kind, setup.models), at.href("model")));
    for (const [key, title] of [["approval_policy", t("agent_approvals")], ["sandbox_mode", t("agent_sandbox")]] as const) {
      const value = setup.codex?.[key] ?? null;
      // Set another way (a table, or default_permissions over the sandbox): the file is the place to change it.
      const custom = value !== null && !value.editable;
      settings.push(navRow(title, custom ? t("agent_codex_custom") : codexTitle(value?.value ?? null, value?.known ?? []), custom ? at.file(setup.settingsFile.path) : at.href("codex", key)));
    }
  }
  settings.push(navRow(setup.settingsFile.name, null, at.file(setup.settingsFile.path)));
  out.push(section(t("agent_settings")), rows(...settings), footnote(t("agent_saved_to", ltr(setup.folderShown), setup.host)));
  return out;
}

// ---- Documents ----

const listTitles: Record<string, string> = {
  skill: "agent_skills",
  subagent: "agent_subagents",
  command: "agent_commands",
  memory: "agent_memory",
  rule: "agent_rules",
};

/** The header over the Markdown text of one document. */
const bodyTitles: Record<string, string> = {
  skill: "agent_instructions",
  subagent: "agent_system_prompt",
  command: "agent_prompt",
  memory: "agent_note",
  rule: "agent_rule",
};

/** Skills and subagents can be made here; their front matter carries the name, and the folder or file is named after it. */
const namesFile = (doc: string): boolean => doc === "skill" || doc === "subagent";

const newTitle = (doc: string): string => t(doc === "subagent" ? "agent_new_subagent" : "agent_new_skill");

/** The apps' name rule (AgentDocuments.nameProblem), checked as the name is typed; the server checks it again. */
function nameProblem(name: string, doc: string): string | null {
  if (name === "") return "agent_name_required";
  if (name.length > 64 || !/^[a-z0-9][a-z0-9-]*$/.test(name)) return "agent_name_rule";
  if (doc === "skill" && (name === "synced" || name.startsWith("anthropic-skills"))) return "agent_name_reserved";
  return null;
}

function documentsView(at: Place, doc: string): View {
  const add = namesFile(doc) ? h("a", { class: "bar-action button-link", href: at.document(doc) }, newTitle(doc)) : null;
  const bar = topBar(listTitles[doc] ? t(listTitles[doc]) : doc, at.href(), null, add);
  const body = h("div", { class: "documents" });
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  let closed = false;

  const render = (documents: Documents): void => {
    const items = documents.items;
    const out: HTMLElement[] = [];
    if (items.length === 0) out.push(footnote(t("agent_none_yet")));
    let groups: [string | null, Doc[]][];
    if (doc === "skill") {
      groups = ([[null, items.filter((item) => !item.readOnly)], ["synced", items.filter((item) => item.readOnly)]] as [string | null, Doc[]][])
        .filter(([, list]) => list.length > 0);
    } else if (doc === "memory") {
      const byGroup = new Map<string, Doc[]>();
      for (const item of items) byGroup.set(item.group ?? "", [...(byGroup.get(item.group ?? "") ?? []), item]);
      groups = [...byGroup.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    } else {
      groups = [[null, items]];
    }
    for (const [group, list] of groups) {
      // Codex's top-level memories have no group: no header over them.
      if (group) out.push(section(doc === "skill" ? t("agent_synced_section") : documents.projects[group] ?? group));
      out.push(rows(...list.map((item) => navRow(item.name, null, at.document(doc, item.path), item.description ?? item.excerpt, item.readOnly))));
      if (doc === "skill" && group === "synced") out.push(footnote(t("agent_synced_footer")));
    }
    body.replaceChildren(...out);
  };
  // Read each time it shows: what was made, renamed or deleted since shows.
  showRead(body, keptDocuments(at, doc), () => readDocuments(at, doc), render, () => closed);
  return { el, close: () => void (closed = true) };
}

/**
 * One skill, subagent, command, memory note or rule as a form: its name,
 * description and Markdown text. Nothing is written until Save, and Save
 * reads the file again so keys the form does not show are kept.
 */
function documentView(at: Place, doc: string, docPath: string | null): View {
  const creating = docPath === null;
  const list = at.href("documents", doc);
  const save = h("button", { class: "primary bar-action", type: "button", disabled: true }, t("agent_save"));
  const form = formBar(creating ? newTitle(doc) : "", list, save, () => discard());
  const { bar } = form;
  if (creating) bar.querySelector(".back")?.setAttribute("aria-label", t("agent_cancel"));
  const body = h("div", { class: "form-page" });
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  const showsName = namesFile(doc);
  // Claude Code needs a subagent's description, and Codex skips a skill without one.
  const needsDescription = doc === "subagent" || (doc === "skill" && at.kind === "codex");

  let closed = false;
  let ready = false;
  let readOnly = false;
  let saving = false;
  let deleting = false;
  let done = false;
  let taken = false;
  let summary: Doc | null = null;
  let documents: Documents | null = null;
  const saved = { name: "", description: "", body: "" };

  const nameField = h("input", {
    class: "field-input",
    type: "text",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: doc === "subagent" ? "code-reviewer" : "release-notes",
    "aria-label": t("agent_name"),
  });
  const nameNote = h("p", { class: "field-problem", hidden: true });
  const descriptionField = h("textarea", { class: "field-input", rows: 2, "aria-label": t("agent_description") });
  const bodyField = h("textarea", { class: "field-input body-text", rows: 12, placeholder: t("agent_markdown_placeholder"), "aria-label": t(bodyTitles[doc] ?? "agent_note") });
  const pathNote = footnote("");
  const errorNote = footnote("", true);
  errorNote.hidden = true;

  const values = () => ({ name: nameField.value.trim(), description: descriptionField.value.trim(), body: bodyField.value });
  const dirty = (): boolean => {
    const now = values();
    return (showsName && now.name !== saved.name) || now.description !== saved.description || now.body !== saved.body;
  };

  function update(): void {
    if (!ready) return;
    const now = values();
    const problemKey = showsName && (creating || now.name !== saved.name) ? nameProblem(now.name, doc) : null;
    const shown = taken ? t("agent_name_taken") : now.name !== "" && problemKey ? t(problemKey) : null;
    nameNote.textContent = shown ?? "";
    nameNote.hidden = shown === null;
    nameField.classList.toggle("invalid", shown !== null);
    save.disabled = !(!readOnly && !saving && !deleting && dirty() && problemKey === null && (!needsDescription || now.description !== ""));
    form.dirty(!creating && !done && dirty());
    if (creating && documents?.newShown) pathNote.textContent = t("agent_saved_to", documents.newShown.replace("{name}", now.name || "…"), documents.host);
  }

  function discard(): void {
    nameField.value = saved.name;
    descriptionField.value = saved.description;
    bodyField.value = saved.body;
    taken = false;
    errorNote.hidden = true;
    update();
  }

  // Cancel on a new one is a choice to drop it: leaving then doesn't ask.
  if (creating) bar.querySelector(".back")?.addEventListener("click", () => void (done = true));

  for (const field of [nameField, descriptionField, bodyField]) {
    field.addEventListener("input", () => {
      if (field === nameField) taken = false;
      update();
    });
  }

  save.addEventListener("click", () => {
    if (save.disabled) return;
    saving = true;
    errorNote.hidden = true;
    update();
    void busy(save, async () => {
      const now = values();
      try {
        if (creating) {
          await api("POST", at.api("documents", doc), { name: now.name, description: now.description, body: now.body });
        } else if (summary) {
          // Only what the form changed goes, so the rest of the file stays as the host has it.
          await api("PUT", at.api("documents", doc), {
            path: summary.path,
            savedName: saved.name,
            name: showsName && now.name !== saved.name ? now.name : undefined,
            description: now.description !== saved.description ? now.description : undefined,
            body: now.body !== saved.body ? now.body : undefined,
          });
        }
        // Saved, the form leaves with its spinner, as the new-session form does.
        done = true;
        leave(list);
      } catch (error) {
        saving = false;
        if (error instanceof ApiError && error.code === "name_taken") taken = true;
        else {
          errorNote.textContent = message(error);
          errorNote.hidden = false;
        }
        update();
      }
    });
  });

  function deleteRow(item: Doc): HTMLElement {
    const button = h("button", { class: "row-button danger", type: "button" }, t("agent_delete"));
    button.addEventListener("click", () => {
      if (deleting) return;
      // There is no Recycle Bin here: it goes for good, so it asks first.
      modal(null, h("p", null, t("agent_delete_for_good", item.name)), [
        { label: t("agent_cancel") },
        {
          label: t("agent_delete"),
          danger: true,
          act: () => {
            deleting = true;
            errorNote.hidden = true;
            update();
            void busy(button, async () => {
              try {
                await api("DELETE", `${at.api("documents", doc)}?item=${encodeURIComponent(item.item)}`);
                done = true;
                leave(list);
              } catch (error) {
                deleting = false;
                errorNote.textContent = message(error);
                errorNote.hidden = false;
                update();
              }
            });
          },
        },
      ]).showModal();
    });
    return button;
  }

  function render(): void {
    readOnly = summary?.readOnly === true;
    // A synced skill: read only rather than disabled, so the text keeps its contrast and can be copied.
    for (const field of [nameField, descriptionField, bodyField]) field.readOnly = readOnly;
    save.hidden = readOnly;
    if (summary) setTitle(bar, summary.name);
    const out: HTMLElement[] = [];
    if (showsName) {
      out.push(section(t("agent_name")), nameField, nameNote);
      if (!readOnly) out.push(footnote(t("agent_name_rule")));
    }
    out.push(section(t("agent_description")), descriptionField);
    if (doc === "skill") out.push(footnote(t("agent_skill_description_footer", agentName(at.kind))));
    if (doc === "subagent") out.push(footnote(t("agent_subagent_description_footer", agentName(at.kind))));
    out.push(section(t(bodyTitles[doc] ?? "agent_note")), bodyField);
    if (readOnly) pathNote.textContent = t("agent_synced_footer");
    else if (summary && documents) pathNote.textContent = t("agent_saved_to", summary.shown, documents.host);
    out.push(pathNote, errorNote);
    if (summary) {
      const actions = [navRow(t("agent_view_file"), null, at.file(summary.path))];
      // Memory notes are the agent's to keep.
      if (!readOnly && doc !== "memory") actions.push(deleteRow(summary));
      out.push(h("div", { class: "row-group actions" }, ...actions));
    }
    body.replaceChildren(...out);
    ready = true;
    update();
  }

  void (async () => {
    body.replaceChildren(spinnerRow(t("agent_loading")));
    try {
      documents = keptDocuments(at, doc) ?? (await readDocuments(at, doc));
      if (!creating) {
        summary = documents.items.find((item) => item.path === docPath) ?? null;
        // Kept from before, the list may predate it: read it again once.
        if (!summary) {
          documents = await readDocuments(at, doc);
          summary = documents.items.find((item) => item.path === docPath) ?? null;
        }
        if (!summary) throw new Error(t("agent_web_no_longer_there", docPath?.split("/").pop() ?? docPath ?? ""));
        setTitle(bar, summary.name);
        const one = await api<{ description: string; body: string }>("GET", `${at.api("documents", doc, "one")}?path=${encodeURIComponent(summary.path)}`);
        saved.name = summary.name;
        saved.description = one.description;
        saved.body = one.body;
        nameField.value = saved.name;
        descriptionField.value = saved.description;
        bodyField.value = saved.body;
        // As the field gives it back, so an untouched form is not a changed one.
        saved.body = bodyField.value;
      }
      if (!closed) render();
    } catch (error) {
      if (!closed) body.replaceChildren(problem(error));
    }
  })();

  return {
    el,
    close: () => void (closed = true),
    unsaved: () => ready && !done && dirty(),
  };
}

// ---- One file ----

/**
 * One of the agent's text files (its instructions, settings.json,
 * config.toml, or a document as it is), read when opened and written whole
 * on Save. A file that changed on the host since it was read, as when the
 * CLI saved a setting meanwhile, is not written over.
 */
function fileView(at: Place, filePath: string): View {
  // Back goes to whichever page opened it.
  const back = previousRoute() ?? at.href();
  const name = filePath.split("/").pop() || filePath;
  const save = h("button", { class: "primary bar-action", type: "button", disabled: true, hidden: true }, t("agent_save"));
  const form = formBar(name, back, save, () => discard());
  const field = h("textarea", {
    class: "field-input file-text",
    spellcheck: "false",
    autocapitalize: "off",
    autocomplete: "off",
    "aria-label": name,
    placeholder: name.endsWith(".md") ? t("agent_markdown_placeholder") : null,
  });
  const errorNote = footnote("", true);
  errorNote.hidden = true;
  const pathNote = footnote("");
  const body = h("div", { class: "form-page" });
  const el = h("div", null, form.bar, h("main", { class: "page" }, body));
  let closed = false;
  let ready = false;
  let saving = false;
  let done = false;
  let saved = "";
  let readAt: number | null = null;
  let host = "";
  // A file with Windows line ends keeps them: the field gives lines back with "\n" only.
  let crlf = false;

  const dirty = (): boolean => ready && field.value !== saved;
  const update = (): void => {
    save.disabled = !dirty() || saving;
    form.dirty(dirty() && !done);
  };

  function discard(): void {
    field.value = saved;
    errorNote.hidden = true;
    update();
  }

  field.addEventListener("input", () => {
    errorNote.hidden = true;
    update();
  });

  save.addEventListener("click", () => {
    if (save.disabled) return;
    saving = true;
    update();
    void busy(save, async () => {
      try {
        const text = crlf ? field.value.replace(/\n/g, "\r\n") : field.value;
        await api("PUT", at.api("file"), { path: filePath, text, readAt });
        done = true;
        leave(back);
      } catch (error) {
        saving = false;
        errorNote.textContent = error instanceof ApiError && error.code === "file_changed" ? t("agent_file_changed", name, host) : message(error);
        errorNote.hidden = false;
        update();
      }
    });
  });

  void (async () => {
    body.replaceChildren(spinnerRow(t("agent_loading")));
    try {
      const file = await api<{ text: string; readAt: number | null; host: string; shown: string }>("GET", `${at.api("file")}?path=${encodeURIComponent(filePath)}`);
      if (closed) return;
      crlf = file.text.includes("\r\n") && !/(^|[^\r])\n/.test(file.text);
      field.value = file.text;
      saved = field.value;
      readAt = file.readAt;
      host = file.host;
      pathNote.textContent = t("agent_saved_to", ltr(file.shown), file.host);
      body.replaceChildren(field, errorNote, pathNote);
      save.hidden = false;
      ready = true;
      update();
    } catch (error) {
      if (!closed) body.replaceChildren(problem(error));
    }
  })();

  return { el, close: () => void (closed = true), unsaved: () => !done && dirty() };
}

// ---- Choices ----

/** One value a choice page offers; null stands for "not set". */
interface Choice { value: string | null; title: string; detail: string | null }

interface Choices {
  options: Choice[];
  selected: string | null;
  allowsOther: boolean;
  footer: string;
  apply(value: string | null): Promise<void>;
}

/**
 * One setting with a few known values, applied when a row is tapped: the
 * tapped row spins until the file is written, and a later tap waits its turn
 * instead of being dropped.
 */
function choiceView(at: Place, title: string, choices: (setup: Setup) => Choices): View {
  const bar = topBar(title, at.href(), null, null);
  const body = h("div", { class: "choices-page" });
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  let closed = false;

  const render = (setup: Setup): void => {
    const config = choices(setup);
    let current = config.selected;
    const extra: string[] = current !== null && !config.options.some((option) => option.value === current) ? [current] : [];
    // undefined: nothing being written, or nothing waiting.
    let applying: string | null | undefined;
    let queued: string | null | undefined;
    const list = h("div", { class: "row-group", role: "radiogroup", "aria-label": title });
    const errorNote = footnote("", true);
    errorNote.hidden = true;

    const choose = (value: string | null): void => {
      if (applying !== undefined) {
        // One write at a time to the same file; the latest tap goes next.
        queued = value;
        draw();
        return;
      }
      if (value === current) return;
      applying = value;
      errorNote.hidden = true;
      draw();
      void (async () => {
        let next: string | null = value;
        for (;;) {
          try {
            await config.apply(next);
            current = next;
          } catch (error) {
            errorNote.textContent = message(error);
            errorNote.hidden = false;
          }
          const waiting = queued;
          queued = undefined;
          if (waiting === undefined || waiting === current) break;
          next = waiting;
          applying = next;
          if (!closed) draw();
        }
        applying = undefined;
        if (!closed) draw();
      })();
    };

    const askOther = (): void => {
      const field = h("input", { class: "field-input", type: "text", autocomplete: "off", autocapitalize: "off", spellcheck: "false", "aria-label": title });
      field.value = current ?? "";
      const dialog = modal(title, field, [
        { label: t("agent_cancel") },
        {
          label: t("agent_ok"),
          primary: true,
          act: () => {
            const value = field.value.trim() || null;
            if (value !== null && !config.options.some((option) => option.value === value) && !extra.includes(value)) extra.push(value);
            choose(value);
          },
        },
      ]);
      field.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || event.isComposing) return;
        event.preventDefault();
        dialog.querySelector<HTMLButtonElement>(".sheet-actions button.primary")?.click();
      });
      dialog.showModal();
      field.select();
    };

    function draw(): void {
      const all = [...config.options, ...extra.map((value) => ({ value, title: value, detail: null }))];
      list.replaceChildren(
        ...all.map((option) => {
          const spinning = (applying !== undefined && applying === option.value) || (queued !== undefined && queued === option.value);
          // While a pick is written, its row spins and none shows as picked.
          const checked = !spinning && applying === undefined && option.value === current;
          const row = h(
            "button",
            { class: "choice-row", type: "button", role: "radio", "aria-checked": checked ? "true" : "false" },
            h("span", { class: checked ? "radio on" : "radio", "aria-hidden": "true" }),
            h("span", { class: "choice-text" }, h("span", { class: "choice-title" }, option.title), option.detail ? h("span", { class: "choice-detail" }, option.detail) : null),
            spinning ? h("span", { class: "spinner", "aria-hidden": "true" }) : null,
          );
          row.addEventListener("click", () => choose(option.value));
          return row;
        }),
      );
      if (config.allowsOther) {
        const other = h("button", { class: "nav-row", type: "button" }, h("span", { class: "nav-text" }, h("span", { class: "nav-title" }, t("agent_other_value"))), h("span", { class: "nav-more", "aria-hidden": "true" }, "›"));
        other.addEventListener("click", askOther);
        list.appendChild(other);
      }
    }

    draw();
    body.replaceChildren(list, errorNote, footnote(config.footer));
  };

  // The setup the tab just read, as in the apps: read again, it would redraw the rows under a tap.
  showRead(body, keptSetup(at), () => readSetup(at), render, () => closed, false);
  return { el, close: () => void (closed = true) };
}

/** The model: Claude Code's alias in settings.json, or Codex's model in config.toml. */
function modelView(at: Place): View {
  return choiceView(at, t("agent_model"), (setup) => {
    const apply = (value: string | null): Promise<void> =>
      api("PUT", at.api("settings", "model"), { value }).then(() => {
        if (setup.claude) setup.claude.model = value;
        if (setup.codex) setup.codex.model = value;
      });
    if (at.kind === "claude") {
      return {
        options: (setup.claude?.models ?? [null]).map((model) => ({ value: model, title: modelTitle(model, "claude"), detail: modelDetail(model, "claude") })),
        selected: setup.claude?.model ?? null,
        allowsOther: true,
        footer: t("agent_saved_to", "settings.json", setup.host),
        apply,
      };
    }
    // The models Codex's `/model` lists, in its words; Other… takes any other name.
    return {
      options: [
        { value: null, title: t("agent_mode_unset"), detail: unsetDetail("codex") },
        ...setup.models.map((model) => ({ value: model.id, title: model.title ?? model.id, detail: model.detail ?? null })),
      ],
      selected: setup.codex?.model ?? null,
      allowsOther: true,
      footer: t("agent_saved_to", "config.toml", setup.host),
      apply,
    };
  });
}

/** Codex's approvals or sandbox: one key of config.toml. */
function codexView(at: Place, key: "approval_policy" | "sandbox_mode"): View {
  return choiceView(at, t(key === "approval_policy" ? "agent_approvals" : "agent_sandbox"), (setup) => {
    const value = setup.codex?.[key] ?? null;
    const known = value?.known ?? [];
    return {
      options: [null, ...known].map((option) => ({ value: option, title: codexTitle(option, known), detail: codexDetail(option, known) })),
      selected: value?.value ?? null,
      allowsOther: false,
      footer: t("agent_saved_to", "config.toml", setup.host),
      apply: (next) =>
        api("PUT", at.api("settings", key), { value: next }).then(() => {
          if (value) value.value = next;
        }),
    };
  });
}

// ---- Permissions ----

interface PermissionsAnswer {
  mode?: string | null;
  modes?: (string | null)[];
  allow?: string[];
  deny?: string[];
  unreadable?: string;
  path: string;
  host: string;
}

interface PermissionsForm { mode: string | null; allow: string[]; deny: string[] }

/** "manual" in the file is the Manual row. */
const selectedMode = (mode: string | null): string | null => (mode === "manual" ? "default" : mode);

/**
 * The permission part of Claude Code's settings.json as a form: the default
 * mode and the allow and deny rules. Nothing is written until Save, and Save
 * reads the file again so a change made on the host in between is kept.
 */
function permissionsView(at: Place): View {
  const save = h("button", { class: "primary bar-action", type: "button", disabled: true, hidden: true }, t("agent_save"));
  // Discard leaves, as in the apps: what it drops is the form.
  const form = formBar(t("agent_permissions"), at.href(), save, () => {
    discarded = true;
    leave(at.href());
  });
  const body = h("div", { class: "form-page" });
  const el = h("div", null, form.bar, h("main", { class: "page" }, body));
  let closed = false;
  let discarded = false;
  let saving = false;
  let saved: PermissionsForm | null = null;
  let draft: PermissionsForm = { mode: null, allow: [], deny: [] };
  let modes: (string | null)[] = [];
  let answer: PermissionsAnswer | null = null;
  const errorNote = footnote("", true);
  errorNote.hidden = true;

  const dirty = (): boolean => saved !== null && JSON.stringify(draft) !== JSON.stringify(saved);
  const update = (): void => {
    save.disabled = !dirty() || saving;
    form.dirty(dirty());
  };

  function addRule(which: "allow" | "deny"): void {
    const field = h("input", {
      class: "field-input mono",
      type: "text",
      autocomplete: "off",
      autocapitalize: "off",
      spellcheck: "false",
      placeholder: which === "allow" ? "Bash(git log:*)" : "Read(./.env)",
      "aria-label": t("agent_rule"),
    });
    const ok = (): void => {
      const rule = field.value.trim();
      const list = draft[which];
      if (rule !== "" && !list.includes(rule)) {
        draft = { ...draft, [which]: [...list, rule] };
        draw();
      }
    };
    const dialog = modal(t(which === "allow" ? "agent_always_allow" : "agent_never_allow"), field, [
      { label: t("agent_cancel") },
      { label: t("agent_ok"), primary: true, act: ok },
    ]);
    field.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" || event.isComposing) return;
      event.preventDefault();
      dialog.querySelector<HTMLButtonElement>(".sheet-actions button.primary")?.click();
    });
    dialog.showModal();
    field.focus();
  }

  function ruleRows(which: "allow" | "deny"): HTMLElement {
    return rows(
      ...draft[which].map((rule) => {
        const remove = h("button", { class: "rule-delete", type: "button", "aria-label": t("agent_web_delete_named", rule), title: t("agent_delete") }, "×");
        remove.addEventListener("click", () => {
          draft = { ...draft, [which]: draft[which].filter((other) => other !== rule) };
          draw();
        });
        return h("div", { class: "rule-row" }, h("span", { class: "rule-text" }, rule), remove);
      }),
      (() => {
        const add = h("button", { class: "row-button add-rule", type: "button" }, t("agent_add_rule"));
        add.addEventListener("click", () => addRule(which));
        return add;
      })(),
    );
  }

  function draw(): void {
    if (!answer) return;
    if (answer.unreadable !== undefined) {
      save.hidden = true;
      body.replaceChildren(
        h("p", null, t("agent_permissions_unreadable")),
        footnote(answer.unreadable),
        rows(navRow(t("agent_view_file"), null, at.file(answer.path))),
      );
      return;
    }
    save.hidden = false;
    const chosen = selectedMode(draft.mode);
    const modeList = h(
      "div",
      { class: "row-group", role: "radiogroup", "aria-label": t("agent_default_mode") },
      ...modes.map((mode) => {
        const checked = mode === chosen;
        const row = h(
          "button",
          { class: "choice-row", type: "button", role: "radio", "aria-checked": checked ? "true" : "false" },
          h("span", { class: checked ? "radio on" : "radio", "aria-hidden": "true" }),
          h("span", { class: "choice-text" }, h("span", { class: "choice-title" }, modeTitle(mode)), h("span", { class: "choice-detail" }, modeDetail(mode, "claude") ?? "")),
        );
        row.addEventListener("click", () => {
          // Tapping the row already picked changes nothing, so "manual" stays as the file has it.
          if (mode === selectedMode(draft.mode)) return;
          draft = { ...draft, mode };
          draw();
        });
        return row;
      }),
    );
    body.replaceChildren(
      section(t("agent_default_mode")),
      modeList,
      section(t("agent_always_allow")),
      ruleRows("allow"),
      section(t("agent_never_allow")),
      ruleRows("deny"),
      footnote(t("agent_rules_footer")),
      rows(navRow(t("agent_view_file"), null, at.file(answer.path))),
      footnote(t("agent_permissions_footer", answer.host)),
      errorNote,
    );
    update();
  }

  const load = (): Promise<void> =>
    api<PermissionsAnswer>("GET", at.api("permissions")).then((next) => {
      answer = next;
      if (next.unreadable === undefined) {
        saved = { mode: next.mode ?? null, allow: next.allow ?? [], deny: next.deny ?? [] };
        draft = { ...saved, allow: [...saved.allow], deny: [...saved.deny] };
        modes = next.modes ?? [null];
      }
      if (!closed) draw();
    });

  save.addEventListener("click", () => {
    if (save.disabled) return;
    saving = true;
    errorNote.hidden = true;
    update();
    void busy(save, async () => {
      try {
        await api("PUT", at.api("permissions"), draft);
        // Saved, the form shows the file as it is now.
        await load();
        if (lastSetup?.key === at.key && lastSetup.setup.claude) lastSetup.setup.claude.mode = draft.mode;
      } catch (error) {
        errorNote.textContent = message(error);
        errorNote.hidden = false;
      } finally {
        saving = false;
        update();
      }
    });
  });

  body.replaceChildren(spinnerRow(t("agent_loading")));
  const first = (): void => {
    load().catch((error) => {
      if (!closed) body.replaceChildren(failed(error, () => {
        body.replaceChildren(spinnerRow(t("agent_loading")));
        first();
      }));
    });
  };
  first();
  return { el, close: () => void (closed = true), unsaved: () => !discarded && dirty() };
}

// ---- Plugins ----

/**
 * Claude Code's installed plugins with a switch each, saved to
 * enabledPlugins in settings.json; Codex's are listed, since Codex turns
 * them on and off itself with /plugins.
 */
function pluginsView(at: Place): View {
  const bar = topBar(t("agent_plugins"), at.href(), null, null);
  const body = h("div", { class: "plugins" });
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  let closed = false;

  const render = (setup: Setup): void => {
    if (at.kind === "codex") {
      body.replaceChildren(
        setup.codexPlugins.length === 0 ? footnote(t("agent_none_yet")) : rows(
          ...setup.codexPlugins.map((plugin) => {
            const detail = [plugin.summary, [plugin.version, plugin.marketplace].filter(Boolean).join(" · ")].filter(Boolean).join("\n");
            return h("div", { class: "plugin-row" }, h("span", { class: "nav-text" }, h("span", { class: "nav-title" }, plugin.title), detail ? h("span", { class: "nav-detail" }, detail) : null));
          }),
        ),
        footnote(t("agent_codex_plugins_footer")),
      );
      return;
    }
    const errorNote = footnote("", true);
    errorNote.hidden = true;
    const list = setup.plugins.map((plugin) => {
      const toggle = h("input", { class: "switch", type: "checkbox", role: "switch", "aria-label": plugin.name });
      toggle.checked = plugin.enabled;
      const spinner = h("span", { class: "spinner", "aria-hidden": "true", hidden: true });
      toggle.addEventListener("change", () => {
        const on = toggle.checked;
        toggle.disabled = true;
        spinner.hidden = false;
        errorNote.hidden = true;
        api("PUT", at.api("settings", "plugin"), { value: plugin.key, enabled: on })
          .then(() => void (plugin.enabled = on))
          .catch((error) => {
            toggle.checked = plugin.enabled;
            errorNote.textContent = message(error);
            errorNote.hidden = false;
          })
          .finally(() => {
            toggle.disabled = false;
            spinner.hidden = true;
          });
      });
      return h(
        "label",
        { class: "plugin-row" },
        h("span", { class: "nav-text" }, h("span", { class: "nav-title" }, plugin.name), plugin.marketplace ? h("span", { class: "nav-detail" }, plugin.marketplace) : null),
        spinner,
        toggle,
      );
    });
    body.replaceChildren(
      setup.plugins.length === 0 ? footnote(t("agent_none_yet")) : rows(...list),
      errorNote,
      footnote(t("agent_saved_to", "settings.json", setup.host)),
    );
  };

  showRead(body, keptSetup(at), () => readSetup(at), render, () => closed, false);
  return { el, close: () => void (closed = true) };
}
