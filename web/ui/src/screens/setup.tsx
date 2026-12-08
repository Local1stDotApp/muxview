// Setup, as the apps' Setup tab: the agent's instructions, its documents
// (memory, rules, skills, subagents, commands), its model, permissions and
// plugins, and its settings file, each read from the host when its page
// opens. A picked value is written at once and a form on Save; the server
// reads the file again first, so only what the page changed is replaced.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, ApiError, path } from "../core/api";
import { ltr, t, tn } from "../core/l10n";
import { leave, previousRoute } from "../core/nav";
import { agentName, modeDetail, modeTitle, modelDetail, modelTitle, unsetDetail } from "../core/options";
import type { ModelChoice } from "../core/options";
import { message } from "../core/toast";
import { keep, keptValue, useResource } from "../app/resource";
import { agentHref, setUnsaved } from "../app/router";
import type { Route, SetupPage } from "../app/router";
import { BackButton, Bar, Button, Footnote, Loading, NavRow, Problem, Screen, Section, Spinner, useLayout } from "../ui/kit";
import { Sheet } from "../ui/overlays";
import { CheckIcon, CloseIcon, LockIcon, PlusIcon } from "../ui/icons";
import type { AgentInfo } from "./agent";

interface CodexValue {
  value: string | null;
  editable: boolean;
  known: string[];
}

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

interface Documents {
  items: Doc[];
  projects: Record<string, string>;
  host: string;
  newShown: string | null;
}

/** One agent on one host, and the addresses of its Setup pages and calls. */
class Place {
  constructor(
    readonly hostId: string,
    readonly kind: string,
  ) {}

  get key(): string {
    return `${this.hostId}/${this.kind}`;
  }

  href(...parts: string[]): string {
    return [agentHref(this.hostId, this.kind), "setup", ...parts.map(encodeURIComponent)].join("/");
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

const setupKey = (at: Place): string => `setup:${at.key}`;
const documentsKey = (at: Place, doc: string): string => `documents:${at.key}/${doc}`;

const readSetup = (at: Place): Promise<Setup> => api<Setup>("GET", at.api("setup"));
const readDocuments = (at: Place, doc: string): Promise<Documents> =>
  api<Documents>("GET", at.api("documents", doc)).then((documents) => {
    keep(documentsKey(at, doc), documents);
    return documents;
  });

/** The page holds changes not saved yet: leaving asks first, and so does closing the tab. */
function useUnsaved(check: () => boolean): void {
  const latest = useRef(check);
  latest.current = check;
  useEffect(() => {
    setUnsaved(() => latest.current());
    const beforeUnload = (event: BeforeUnloadEvent): void => {
      if (!latest.current()) return;
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", beforeUnload);
    return () => {
      setUnsaved(null);
      window.removeEventListener("beforeunload", beforeUnload);
    };
  }, []);
}

/** A page's Back, which becomes Discard while the page holds changes, as in the apps. */
function FormStart({ back, dirty, onDiscard, label }: { back: string; dirty: boolean; onDiscard: () => void; label?: string }) {
  if (dirty) {
    return (
      <Button variant="ghost" className="bar-text-btn" onClick={onDiscard}>
        {t("agent_discard")}
      </Button>
    );
  }
  return <BackButton href={back} label={label} />;
}

function SaveButton({ busy, disabled, onSave, hidden = false }: { busy: boolean; disabled: boolean; onSave: () => void; hidden?: boolean }) {
  if (hidden) return null;
  return (
    <Button variant="primary" size="sm" busy={busy} disabled={disabled} onClick={onSave} className="bar-action">
      {t("agent_save")}
    </Button>
  );
}

function SetupScreen({ title, start, end, children }: { title: string; start: ReactNode; end?: ReactNode; children: ReactNode }) {
  const layout = useLayout();
  return (
    <Screen bar={<Bar start={start} title={title} end={end} />} className="setup-screen">
      <div className={layout.sidebar ? "page-column wide-pane" : "page-column"}>{children}</div>
    </Screen>
  );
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

/** The Setup tab: shown at once from the last read, and read again, so a change made at the desk shows too. */
export function SetupTab({ host, kind, route, onInfo }: { host: string; kind: string; route: Route; onInfo: (info: Partial<AgentInfo>) => void }) {
  const at = useMemo(() => new Place(host, kind), [host, kind]);
  const setup = useResource(setupKey(at), () => readSetup(at));
  const data = setup.data;
  useEffect(() => {
    if (data) onInfo({ name: data.home.name, host: data.host, canStart: data.canStart });
  }, [data, onInfo]);
  if (!data) return setup.loading ? <Loading label={t("agent_loading")} /> : <Problem error={setup.error} retry={setup.reload} />;
  const selected = route.page === "setup" ? route.setup : null;
  return (
    <div className="setup">
      {setup.error ? <Footnote bad>{message(setup.error)}</Footnote> : null}
      <SetupRows at={at} setup={data} selected={selected} />
    </div>
  );
}

function SetupRows({ at, setup, selected }: { at: Place; setup: Setup; selected: SetupPage | null }) {
  const kind = at.kind;
  const count = (doc: string): number => (setup.counts[doc] ?? 0) + (doc === "skill" ? setup.syncedSkills : 0);
  const isCurrent = (page: SetupPage): boolean => selected !== null && JSON.stringify(selected) === JSON.stringify(page);
  const documents = (doc: string, title: string, value: string) => (
    <NavRow key={doc} title={title} value={value} href={at.href("documents", doc)} current={isCurrent({ name: "documents", doc })} />
  );
  const notes = () => documents("memory", t("agent_memory"), tn("agent_notes_count", count("memory")));

  const instructions: ReactNode[] = [
    <NavRow
      key="instructions"
      title={t("agent_global_instructions")}
      value={ltr(setup.instructions.shown)}
      href={at.file(setup.instructions.path)}
      current={isCurrent({ name: "file", path: setup.instructions.path })}
    />,
  ];
  if (kind === "claude") instructions.push(notes());
  // Codex writes memories only where the feature is on; the row shows once there are some.
  if (kind === "codex" && count("memory") > 0) instructions.push(notes());
  // Grok Build reads rules as Claude Code does; the row shows once there are some.
  if ((kind === "claude" || kind === "grok") && count("rule") > 0) instructions.push(documents("rule", t("agent_rules"), String(count("rule"))));

  const extend: ReactNode[] = [documents("skill", t("agent_skills"), String(count("skill")))];
  if (kind === "claude" || (kind === "grok" && count("subagent") > 0)) extend.push(documents("subagent", t("agent_subagents"), String(count("subagent"))));
  // Commands became skills; the row shows while there are some.
  if (kind === "claude" && count("command") > 0) extend.push(documents("command", t("agent_commands"), String(count("command"))));
  if (kind === "claude" && setup.plugins.length > 0)
    extend.push(<NavRow key="plugins" title={t("agent_plugins")} value={String(setup.plugins.length)} href={at.href("plugins")} current={isCurrent({ name: "plugins" })} />);
  if (kind === "codex" && setup.codexPlugins.length > 0)
    extend.push(<NavRow key="plugins" title={t("agent_plugins")} value={String(setup.codexPlugins.length)} href={at.href("plugins")} current={isCurrent({ name: "plugins" })} />);

  // Grok's and the Antigravity CLI's settings are their files as they are: no forms for them.
  const settings: ReactNode[] = [];
  if (kind === "claude") {
    settings.push(<NavRow key="model" title={t("agent_model")} value={modelTitle(setup.claude?.model, kind)} href={at.href("model")} current={isCurrent({ name: "model" })} />);
    settings.push(
      <NavRow key="permissions" title={t("agent_permissions")} value={modeTitle(setup.claude?.mode)} href={at.href("permissions")} current={isCurrent({ name: "permissions" })} />,
    );
  } else if (kind === "codex") {
    settings.push(
      <NavRow key="model" title={t("agent_model")} value={modelTitle(setup.codex?.model, kind, setup.models)} href={at.href("model")} current={isCurrent({ name: "model" })} />,
    );
    for (const [key, title] of [
      ["approval_policy", t("agent_approvals")],
      ["sandbox_mode", t("agent_sandbox")],
    ] as const) {
      const value = setup.codex?.[key] ?? null;
      // Set another way (a table, or default_permissions over the sandbox): the file is the place to change it.
      const custom = value !== null && !value.editable;
      settings.push(
        <NavRow
          key={key}
          title={title}
          value={custom ? t("agent_codex_custom") : codexTitle(value?.value ?? null, value?.known ?? [])}
          href={custom ? at.file(setup.settingsFile.path) : at.href("codex", key)}
          current={isCurrent({ name: "codex", key })}
        />,
      );
    }
  }
  settings.push(
    <NavRow key="file" title={setup.settingsFile.name} href={at.file(setup.settingsFile.path)} current={isCurrent({ name: "file", path: setup.settingsFile.path })} />,
  );

  return (
    <>
      <Section title={t("agent_instructions")}>{instructions}</Section>
      <Section title={t("agent_extend")}>{extend}</Section>
      <Section title={t("agent_settings")} footer={t("agent_saved_to", ltr(setup.folderShown), setup.host)}>
        {settings}
      </Section>
    </>
  );
}

/** A Setup page for the address after `#/h/{host}/{kind}/setup/`. */
export function SetupPageScreen({ route }: { route: Extract<Route, { page: "setup" }> }) {
  const at = useMemo(() => new Place(route.host, route.kind), [route.host, route.kind]);
  const page = route.setup;
  switch (page.name) {
    case "documents":
      return <DocumentsScreen at={at} doc={page.doc} />;
    case "document":
      return <DocumentScreen at={at} doc={page.doc} docPath={page.path} />;
    case "file":
      return <FileScreen at={at} filePath={page.path} />;
    case "model":
      return <ModelScreen at={at} />;
    case "codex":
      return <CodexScreen at={at} settingKey={page.key} />;
    case "permissions":
      return <PermissionsScreen at={at} />;
    case "plugins":
      return <PluginsScreen at={at} />;
    default:
      return null;
  }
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

function DocumentsScreen({ at, doc }: { at: Place; doc: string }) {
  // Read each time it shows: what was made, renamed or deleted since shows.
  const documents = useResource(documentsKey(at, doc), () => readDocuments(at, doc));
  const title = listTitles[doc] ? t(listTitles[doc]) : doc;
  useEffect(() => {
    document.title = `${title} · Muxview`;
  }, [title]);
  const data = documents.data;
  let body: ReactNode;
  if (!data) body = documents.loading ? <Loading label={t("agent_loading")} /> : <Problem error={documents.error} retry={documents.reload} />;
  else {
    const items = data.items;
    let groups: [string | null, Doc[]][];
    if (doc === "skill") {
      groups = (
        [
          [null, items.filter((item) => !item.readOnly)],
          ["synced", items.filter((item) => item.readOnly)],
        ] as [string | null, Doc[]][]
      ).filter(([, list]) => list.length > 0);
    } else if (doc === "memory") {
      const byGroup = new Map<string, Doc[]>();
      for (const item of items) byGroup.set(item.group ?? "", [...(byGroup.get(item.group ?? "") ?? []), item]);
      groups = [...byGroup.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    } else {
      groups = [[null, items]];
    }
    body = (
      <>
        {documents.error ? <Footnote bad>{message(documents.error)}</Footnote> : null}
        {items.length === 0 ? <Footnote>{t("agent_none_yet")}</Footnote> : null}
        {groups.map(([group, list]) => (
          <Section
            key={group ?? ""}
            // Codex's top-level memories have no group: no header over them.
            title={group ? (doc === "skill" ? t("agent_synced_section") : data.projects[group] ?? group) : undefined}
            footer={doc === "skill" && group === "synced" ? t("agent_synced_footer") : undefined}
          >
            {list.map((item) => (
              <NavRow
                key={item.path}
                title={item.name}
                detail={item.description ?? item.excerpt}
                href={at.document(doc, item.path)}
                leading={item.readOnly ? <LockIcon /> : undefined}
              />
            ))}
          </Section>
        ))}
      </>
    );
  }
  return (
    <SetupScreen
      title={title}
      start={<BackButton href={at.href()} />}
      end={
        namesFile(doc) ? (
          <a className="btn btn-plain btn-sm bar-action" href={at.document(doc)}>
            <PlusIcon size={16} />
            <span className="btn-label">{newTitle(doc)}</span>
          </a>
        ) : null
      }
    >
      {body}
    </SetupScreen>
  );
}

/**
 * One skill, subagent, command, memory note or rule as a form: its name,
 * description and Markdown text. Nothing is written until Save, and Save
 * reads the file again so keys the form does not show are kept.
 */
function DocumentScreen({ at, doc, docPath }: { at: Place; doc: string; docPath: string | null }) {
  const creating = docPath === null;
  const list = at.href("documents", doc);
  const showsName = namesFile(doc);
  // Claude Code needs a subagent's description, and Codex skips a skill without one.
  const needsDescription = doc === "subagent" || (doc === "skill" && at.kind === "codex");

  const [ready, setReady] = useState(false);
  const [failure, setFailure] = useState<unknown>(null);
  const [summary, setSummary] = useState<Doc | null>(null);
  const [documents, setDocuments] = useState<Documents | null>(null);
  const [saved, setSaved] = useState({ name: "", description: "", body: "" });
  const [values, setValues] = useState({ name: "", description: "", body: "" });
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [asking, setAsking] = useState(false);
  const [taken, setTaken] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const done = useRef(false);
  const bodyField = useRef<HTMLTextAreaElement>(null);

  const readOnly = summary?.readOnly === true;
  const now = { name: values.name.trim(), description: values.description.trim(), body: values.body };
  const dirty = ready && ((showsName && now.name !== saved.name) || now.description !== saved.description || now.body !== saved.body);
  useUnsaved(() => !done.current && dirty);

  useEffect(() => {
    let closed = false;
    void (async () => {
      try {
        let found = keptValue<Documents>(documentsKey(at, doc)) ?? (await readDocuments(at, doc));
        let item: Doc | null = null;
        if (!creating) {
          item = found.items.find((candidate) => candidate.path === docPath) ?? null;
          // Kept from before, the list may predate it: read it again once.
          if (!item) {
            found = await readDocuments(at, doc);
            item = found.items.find((candidate) => candidate.path === docPath) ?? null;
          }
          if (!item) throw new Error(t("agent_web_no_longer_there", docPath?.split("/").pop() ?? docPath ?? ""));
          const one = await api<{ description: string; body: string }>("GET", `${at.api("documents", doc, "one")}?path=${encodeURIComponent(item.path)}`);
          // As the field gives it back, so an untouched form is not a changed one.
          const body = one.body.replace(/\r\n?/g, "\n");
          const next = { name: item.name, description: one.description, body };
          if (closed) return;
          setSaved({ name: next.name, description: next.description.trim(), body });
          setValues(next);
        }
        if (closed) return;
        setDocuments(found);
        setSummary(item);
        setReady(true);
      } catch (problem) {
        if (!closed) setFailure(problem);
      }
    })();
    return () => {
      closed = true;
    };
  }, [at, doc, docPath, creating]);

  const title = summary?.name ?? (creating ? newTitle(doc) : "");
  useEffect(() => {
    if (title) document.title = `${title} · Muxview`;
  }, [title]);

  const problemKey = showsName && (creating || now.name !== saved.name) ? nameProblem(now.name, doc) : null;
  const nameNote = taken ? t("agent_name_taken") : now.name !== "" && problemKey ? t(problemKey) : null;
  const canSave = ready && !readOnly && !saving && !deleting && dirty && problemKey === null && (!needsDescription || now.description !== "");

  const save = (): void => {
    if (!canSave) return;
    setSaving(true);
    setError(null);
    void (async () => {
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
        done.current = true;
        leave(list);
      } catch (problem) {
        setSaving(false);
        if (problem instanceof ApiError && problem.code === "name_taken") setTaken(true);
        else setError(message(problem));
      }
    })();
  };

  const remove = (): void => {
    if (!summary) return;
    setAsking(false);
    setDeleting(true);
    setError(null);
    api("DELETE", `${at.api("documents", doc)}?item=${encodeURIComponent(summary.item)}`)
      .then(() => {
        done.current = true;
        leave(list);
      })
      .catch((problem) => {
        setDeleting(false);
        setError(message(problem));
      });
  };

  const discard = (): void => {
    setValues({ ...saved });
    setTaken(false);
    setError(null);
  };

  let body: ReactNode;
  if (failure) body = <Problem error={failure} />;
  else if (!ready) body = <Loading label={t("agent_loading")} />;
  else {
    const pathNote = readOnly
      ? t("agent_synced_footer")
      : creating && documents?.newShown
        ? t("agent_saved_to", documents.newShown.replace("{name}", now.name || "…"), documents.host)
        : summary && documents
          ? t("agent_saved_to", summary.shown, documents.host)
          : "";
    body = (
      <div className="form">
        {showsName ? (
          <label className="form-field">
            <span className="form-label">{t("agent_name")}</span>
            <input
              className={nameNote ? "field invalid" : "field"}
              type="text"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              dir="auto"
              readOnly={readOnly}
              placeholder={doc === "subagent" ? "code-reviewer" : "release-notes"}
              value={values.name}
              aria-invalid={nameNote ? true : undefined}
              onChange={(event) => {
                setTaken(false);
                setValues({ ...values, name: event.target.value });
              }}
            />
            {nameNote ? <span className="field-problem">{nameNote}</span> : !readOnly ? <span className="form-hint">{t("agent_name_rule")}</span> : null}
          </label>
        ) : null}
        <label className="form-field">
          <span className="form-label">{t("agent_description")}</span>
          <textarea className="field" rows={2} dir="auto" readOnly={readOnly} value={values.description} onChange={(event) => setValues({ ...values, description: event.target.value })} />
          {doc === "skill" ? <span className="form-hint">{t("agent_skill_description_footer", agentName(at.kind))}</span> : null}
          {doc === "subagent" ? <span className="form-hint">{t("agent_subagent_description_footer", agentName(at.kind))}</span> : null}
        </label>
        <label className="form-field">
          <span className="form-label">{t(bodyTitles[doc] ?? "agent_note")}</span>
          <textarea
            ref={bodyField}
            className="field body-text"
            rows={14}
            dir="auto"
            readOnly={readOnly}
            placeholder={t("agent_markdown_placeholder")}
            value={values.body}
            onChange={(event) => setValues({ ...values, body: event.target.value })}
          />
        </label>
        {pathNote ? <Footnote>{pathNote}</Footnote> : null}
        {error ? <Footnote bad>{error}</Footnote> : null}
        {summary ? (
          <Section>
            <NavRow title={t("agent_view_file")} href={at.file(summary.path)} />
            {/* Memory notes are the agent's to keep. */}
            {!readOnly && doc !== "memory" ? (
              <button type="button" className="row row-link row-danger" disabled={deleting} onClick={() => setAsking(true)}>
                <span className="row-text">
                  <span className="row-title">{t("agent_delete")}</span>
                </span>
                {deleting ? <Spinner size={16} /> : null}
              </button>
            ) : null}
          </Section>
        ) : null}
        {/* There is no Recycle Bin here: it goes for good, so it asks first. */}
        <Sheet
          open={asking}
          label={t("agent_delete")}
          onDismiss={() => setAsking(false)}
          actions={[
            { label: t("agent_cancel"), act: () => setAsking(false) },
            { label: t("agent_delete"), danger: true, act: remove },
          ]}
        >
          <p className="sheet-message">{t("agent_delete_for_good", summary?.name ?? "")}</p>
        </Sheet>
      </div>
    );
  }

  return (
    <SetupScreen
      title={title}
      start={
        // Cancel on a new one is a choice to drop it: leaving then doesn't ask.
        creating ? (
          <span onClickCapture={() => (done.current = true)}>
            <BackButton href={list} label={t("agent_cancel")} />
          </span>
        ) : (
          <FormStart back={list} dirty={!done.current && dirty} onDiscard={discard} />
        )
      }
      end={<SaveButton busy={saving} disabled={!canSave} onSave={save} hidden={readOnly || !ready} />}
    >
      {body}
    </SetupScreen>
  );
}

// ---- One file ----

/**
 * One of the agent's text files (its instructions, settings.json,
 * config.toml, or a document as it is), read when opened and written whole
 * on Save. A file that changed on the host since it was read, as when the
 * CLI saved a setting meanwhile, is not written over.
 */
function FileScreen({ at, filePath }: { at: Place; filePath: string }) {
  // Back goes to whichever page opened it.
  const back = useMemo(() => previousRoute() ?? at.href(), [at]);
  const name = filePath.split("/").pop() || filePath;
  const [file, setFile] = useState<{ text: string; readAt: number | null; host: string; shown: string; crlf: boolean } | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [text, setText] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const done = useRef(false);
  const dirty = file !== null && text !== file.text;
  useUnsaved(() => !done.current && dirty);

  useEffect(() => {
    document.title = `${name} · Muxview`;
    let closed = false;
    api<{ text: string; readAt: number | null; host: string; shown: string }>("GET", `${at.api("file")}?path=${encodeURIComponent(filePath)}`).then(
      (read) => {
        if (closed) return;
        // A file with Windows line ends keeps them: the field gives lines back with "\n" only.
        const crlf = read.text.includes("\r\n") && !/(^|[^\r])\n/.test(read.text);
        const shown = read.text.replace(/\r\n?/g, "\n");
        setFile({ ...read, text: shown, crlf });
        setText(shown);
      },
      (problem: unknown) => {
        if (!closed) setFailure(problem);
      },
    );
    return () => {
      closed = true;
    };
  }, [at, filePath, name]);

  const save = (): void => {
    if (!file || !dirty || saving) return;
    setSaving(true);
    setError(null);
    const body = file.crlf ? text.replace(/\n/g, "\r\n") : text;
    api("PUT", at.api("file"), { path: filePath, text: body, readAt: file.readAt })
      .then(() => {
        done.current = true;
        leave(back);
      })
      .catch((problem) => {
        setSaving(false);
        setError(problem instanceof ApiError && problem.code === "file_changed" ? t("agent_file_changed", name, file.host) : message(problem));
      });
  };

  return (
    <SetupScreen
      title={name}
      start={<FormStart back={back} dirty={!done.current && dirty} onDiscard={() => (setText(file?.text ?? ""), setError(null))} />}
      end={<SaveButton busy={saving} disabled={!dirty || saving} onSave={save} hidden={!file} />}
    >
      {failure ? (
        <Problem error={failure} />
      ) : !file ? (
        <Loading label={t("agent_loading")} />
      ) : (
        <div className="form file-form">
          <textarea
            className="field file-text"
            spellCheck={false}
            autoCapitalize="off"
            autoComplete="off"
            dir="auto"
            aria-label={name}
            placeholder={name.endsWith(".md") ? t("agent_markdown_placeholder") : undefined}
            value={text}
            onChange={(event) => {
              setText(event.target.value);
              setError(null);
            }}
          />
          {error ? <Footnote bad>{error}</Footnote> : null}
          <Footnote>{t("agent_saved_to", ltr(file.shown), file.host)}</Footnote>
        </div>
      )}
    </SetupScreen>
  );
}

// ---- Choices ----

/** One value a choice page offers; null stands for "not set". */
interface Choice {
  value: string | null;
  title: string;
  detail: string | null;
}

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
function ChoiceScreen({ at, title, choices }: { at: Place; title: string; choices: (setup: Setup) => Choices }) {
  // The setup the tab just read, as in the apps: read again, it would redraw the rows under a tap.
  const setup = useResource(setupKey(at), () => readSetup(at), false);
  useEffect(() => {
    document.title = `${title} · Muxview`;
  }, [title]);
  return (
    <SetupScreen title={title} start={<BackButton href={at.href()} />}>
      {setup.data ? (
        <ChoiceList key={setupKey(at)} title={title} config={choices(setup.data)} />
      ) : setup.loading ? (
        <Loading label={t("agent_loading")} />
      ) : (
        <Problem error={setup.error} retry={setup.reload} />
      )}
    </SetupScreen>
  );
}

function ChoiceList({ title, config }: { title: string; config: Choices }) {
  const [current, setCurrent] = useState<string | null>(config.selected);
  const [extra, setExtra] = useState<string[]>(() => (config.selected !== null && !config.options.some((option) => option.value === config.selected) ? [config.selected] : []));
  // undefined: nothing being written, or nothing waiting.
  const [applying, setApplying] = useState<string | null | undefined>(undefined);
  const [queued, setQueued] = useState<string | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [other, setOther] = useState<string | null>(null);
  const state = useRef({ applying: undefined as string | null | undefined, queued: undefined as string | null | undefined, current: config.selected, closed: false });
  useEffect(() => {
    state.current.closed = false;
    return () => {
      state.current.closed = true;
    };
  }, []);

  const choose = (value: string | null): void => {
    const s = state.current;
    if (s.applying !== undefined) {
      // One write at a time to the same file; the latest tap goes next.
      s.queued = value;
      setQueued(value);
      return;
    }
    if (value === s.current) return;
    s.applying = value;
    setApplying(value);
    setError(null);
    void (async () => {
      let next: string | null = value;
      for (;;) {
        try {
          await config.apply(next);
          s.current = next;
          if (!s.closed) setCurrent(next);
        } catch (problem) {
          if (!s.closed) setError(message(problem));
        }
        const waiting = s.queued;
        s.queued = undefined;
        if (!s.closed) setQueued(undefined);
        if (waiting === undefined || waiting === s.current) break;
        next = waiting;
        s.applying = next;
        if (!s.closed) setApplying(next);
      }
      s.applying = undefined;
      if (!s.closed) setApplying(undefined);
    })();
  };

  const all = [...config.options, ...extra.map((value) => ({ value, title: value, detail: null }))];
  return (
    <>
      <div className="group">
        <div className="group-rows" role="radiogroup" aria-label={title}>
          {all.map((option) => {
            const spinning = (applying !== undefined && applying === option.value) || (queued !== undefined && queued === option.value);
            // While a pick is written, its row spins and none shows as picked.
            const checked = !spinning && applying === undefined && option.value === current;
            return (
              <button key={option.value ?? ""} type="button" className="row row-link choice-row" role="radio" aria-checked={checked} onClick={() => choose(option.value)}>
                <span className="row-text">
                  <span className="row-title">{option.title}</span>
                  {option.detail ? <span className="row-detail">{option.detail}</span> : null}
                </span>
                <span className="choice-mark" aria-hidden="true">
                  {spinning ? <Spinner size={16} /> : checked ? <CheckIcon size={18} /> : null}
                </span>
              </button>
            );
          })}
          {config.allowsOther ? <NavRow title={t("agent_other_value")} onClick={() => setOther(current ?? "")} /> : null}
        </div>
        {error ? <Footnote bad>{error}</Footnote> : null}
        <div className="group-footer">{config.footer}</div>
      </div>
      <ValueSheet
        open={other !== null}
        title={title}
        initial={other ?? ""}
        onCancel={() => setOther(null)}
        onDone={(text) => {
          setOther(null);
          const value = text.trim() || null;
          if (value !== null && !config.options.some((option) => option.value === value) && !extra.includes(value)) setExtra([...extra, value]);
          choose(value);
        }}
      />
    </>
  );
}

/** A dialog that asks for one line of text. */
function ValueSheet({
  open,
  title,
  initial,
  placeholder,
  mono = false,
  onCancel,
  onDone,
}: {
  open: boolean;
  title: string;
  initial: string;
  placeholder?: string;
  mono?: boolean;
  onCancel: () => void;
  onDone: (text: string) => void;
}) {
  const [text, setText] = useState(initial);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!open) return;
    setText(initial);
    const timer = window.setTimeout(() => field.current?.select(), 30);
    return () => window.clearTimeout(timer);
  }, [open, initial]);
  return (
    <Sheet
      open={open}
      title={title}
      onDismiss={onCancel}
      actions={[
        { label: t("agent_cancel"), act: onCancel },
        { label: t("agent_ok"), primary: true, act: () => onDone(text) },
      ]}
    >
      <input
        ref={field}
        className={mono ? "field mono" : "field"}
        type="text"
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        dir="auto"
        aria-label={title}
        placeholder={placeholder}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
          event.preventDefault();
          onDone(text);
        }}
      />
    </Sheet>
  );
}

/** The model: Claude Code's alias in settings.json, or Codex's model in config.toml. */
function ModelScreen({ at }: { at: Place }) {
  const choices = useCallback(
    (setup: Setup): Choices => {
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
    },
    [at],
  );
  return <ChoiceScreen at={at} title={t("agent_model")} choices={choices} />;
}

/** Codex's approvals or sandbox: one key of config.toml. */
function CodexScreen({ at, settingKey }: { at: Place; settingKey: "approval_policy" | "sandbox_mode" }) {
  const choices = useCallback(
    (setup: Setup): Choices => {
      const value = setup.codex?.[settingKey] ?? null;
      const known = value?.known ?? [];
      return {
        options: [null, ...known].map((option) => ({ value: option, title: codexTitle(option, known), detail: codexDetail(option, known) })),
        selected: value?.value ?? null,
        allowsOther: false,
        footer: t("agent_saved_to", "config.toml", setup.host),
        apply: (next) =>
          api("PUT", at.api("settings", settingKey), { value: next }).then(() => {
            if (value) value.value = next;
          }),
      };
    },
    [at, settingKey],
  );
  return <ChoiceScreen at={at} title={t(settingKey === "approval_policy" ? "agent_approvals" : "agent_sandbox")} choices={choices} />;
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

interface PermissionsForm {
  mode: string | null;
  allow: string[];
  deny: string[];
}

/** "manual" in the file is the Manual row. */
const selectedMode = (mode: string | null): string | null => (mode === "manual" ? "default" : mode);

/**
 * The permission part of Claude Code's settings.json as a form: the default
 * mode and the allow and deny rules. Nothing is written until Save, and Save
 * reads the file again so a change made on the host in between is kept.
 */
function PermissionsScreen({ at }: { at: Place }) {
  const [answer, setAnswer] = useState<PermissionsAnswer | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [saved, setSaved] = useState<PermissionsForm | null>(null);
  const [draft, setDraft] = useState<PermissionsForm>({ mode: null, allow: [], deny: [] });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState<"allow" | "deny" | null>(null);
  const [round, setRound] = useState(0);
  const discarded = useRef(false);
  const dirty = saved !== null && JSON.stringify(draft) !== JSON.stringify(saved);
  useUnsaved(() => !discarded.current && dirty);

  const load = useCallback(
    () =>
      api<PermissionsAnswer>("GET", at.api("permissions")).then((next) => {
        setAnswer(next);
        if (next.unreadable === undefined) {
          const form = { mode: next.mode ?? null, allow: next.allow ?? [], deny: next.deny ?? [] };
          setSaved(form);
          setDraft({ ...form, allow: [...form.allow], deny: [...form.deny] });
        }
      }),
    [at],
  );

  useEffect(() => {
    document.title = `${t("agent_permissions")} · Muxview`;
    setFailure(null);
    load().catch((problem) => setFailure(problem));
  }, [load, round]);

  const save = (): void => {
    if (!dirty || saving) return;
    setSaving(true);
    setError(null);
    api("PUT", at.api("permissions"), draft)
      .then(async () => {
        // Saved, the form shows the file as it is now.
        await load();
        const setup = keptValue<Setup>(setupKey(at));
        if (setup?.claude) setup.claude.mode = draft.mode;
      })
      .catch((problem) => setError(message(problem)))
      .finally(() => setSaving(false));
  };

  const modes = answer?.modes ?? [null];
  let body: ReactNode;
  if (failure && !answer) body = <Problem error={failure} retry={() => setRound((value) => value + 1)} />;
  else if (!answer) body = <Loading label={t("agent_loading")} />;
  else if (answer.unreadable !== undefined) {
    body = (
      <>
        <p className="page-text">{t("agent_permissions_unreadable")}</p>
        <Footnote>{answer.unreadable}</Footnote>
        <Section>
          <NavRow title={t("agent_view_file")} href={at.file(answer.path)} />
        </Section>
      </>
    );
  } else {
    const chosen = selectedMode(draft.mode);
    const rules = (which: "allow" | "deny") => (
      <Section title={t(which === "allow" ? "agent_always_allow" : "agent_never_allow")}>
        {draft[which].map((rule) => (
          <div key={rule} className="row row-static rule-row">
            <span className="row-text">
              <span className="row-title mono">{rule}</span>
            </span>
            <button
              type="button"
              className="icon-btn icon-btn-plain rule-delete"
              aria-label={t("agent_web_delete_named", rule)}
              title={t("agent_delete")}
              onClick={() => setDraft({ ...draft, [which]: draft[which].filter((other) => other !== rule) })}
            >
              <CloseIcon size={16} />
            </button>
          </div>
        ))}
        <button type="button" className="row row-link add-rule" onClick={() => setAdding(which)}>
          <span className="row-leading accent">
            <PlusIcon size={18} />
          </span>
          <span className="row-text">
            <span className="row-title accent-text">{t("agent_add_rule")}</span>
          </span>
        </button>
      </Section>
    );
    body = (
      <>
        <Section title={t("agent_default_mode")}>
          <div role="radiogroup" aria-label={t("agent_default_mode")} className="radio-rows">
            {modes.map((mode) => {
              const checked = mode === chosen;
              return (
                <button
                  key={mode ?? ""}
                  type="button"
                  className="row row-link choice-row"
                  role="radio"
                  aria-checked={checked}
                  onClick={() => {
                    // Tapping the row already picked changes nothing, so "manual" stays as the file has it.
                    if (mode === selectedMode(draft.mode)) return;
                    setDraft({ ...draft, mode });
                  }}
                >
                  <span className="row-text">
                    <span className="row-title">{modeTitle(mode)}</span>
                    <span className="row-detail">{modeDetail(mode, "claude") ?? ""}</span>
                  </span>
                  <span className="choice-mark" aria-hidden="true">
                    {checked ? <CheckIcon size={18} /> : null}
                  </span>
                </button>
              );
            })}
          </div>
        </Section>
        {rules("allow")}
        {rules("deny")}
        <Footnote>{t("agent_rules_footer")}</Footnote>
        <Section>
          <NavRow title={t("agent_view_file")} href={at.file(answer.path)} />
        </Section>
        <Footnote>{t("agent_permissions_footer", answer.host)}</Footnote>
        {error ? <Footnote bad>{error}</Footnote> : null}
      </>
    );
  }

  return (
    <SetupScreen
      title={t("agent_permissions")}
      start={
        <FormStart
          back={at.href()}
          dirty={dirty}
          // Discard leaves, as in the apps: what it drops is the form.
          onDiscard={() => {
            discarded.current = true;
            leave(at.href());
          }}
        />
      }
      end={<SaveButton busy={saving} disabled={!dirty || saving} onSave={save} hidden={!answer || answer.unreadable !== undefined} />}
    >
      {body}
      <ValueSheet
        open={adding !== null}
        title={t(adding === "deny" ? "agent_never_allow" : "agent_always_allow")}
        initial=""
        mono
        placeholder={adding === "deny" ? "Read(./.env)" : "Bash(git log:*)"}
        onCancel={() => setAdding(null)}
        onDone={(text) => {
          const which = adding;
          setAdding(null);
          const rule = text.trim();
          if (!which || rule === "" || draft[which].includes(rule)) return;
          setDraft({ ...draft, [which]: [...draft[which], rule] });
        }}
      />
    </SetupScreen>
  );
}

// ---- Plugins ----

/**
 * Claude Code's installed plugins with a switch each, saved to
 * enabledPlugins in settings.json; Codex's are listed, since Codex turns
 * them on and off itself with /plugins.
 */
function PluginsScreen({ at }: { at: Place }) {
  const setup = useResource(setupKey(at), () => readSetup(at), false);
  useEffect(() => {
    document.title = `${t("agent_plugins")} · Muxview`;
  }, []);
  const data = setup.data;
  let body: ReactNode;
  if (!data) body = setup.loading ? <Loading label={t("agent_loading")} /> : <Problem error={setup.error} retry={setup.reload} />;
  else if (at.kind === "codex") {
    body = (
      <>
        {data.codexPlugins.length === 0 ? (
          <Footnote>{t("agent_none_yet")}</Footnote>
        ) : (
          <Section>
            {data.codexPlugins.map((plugin) => {
              const detail = [plugin.summary, [plugin.version, plugin.marketplace].filter(Boolean).join(" · ")].filter(Boolean).join("\n");
              return (
                <div key={plugin.name} className="row row-static">
                  <span className="row-text">
                    <span className="row-title">{plugin.title}</span>
                    {detail ? <span className="row-detail pre-line">{detail}</span> : null}
                  </span>
                </div>
              );
            })}
          </Section>
        )}
        <Footnote>{t("agent_codex_plugins_footer")}</Footnote>
      </>
    );
  } else {
    body = <ClaudePlugins at={at} setup={data} />;
  }
  return (
    <SetupScreen title={t("agent_plugins")} start={<BackButton href={at.href()} />}>
      {body}
    </SetupScreen>
  );
}

function ClaudePlugins({ at, setup }: { at: Place; setup: Setup }) {
  const [enabled, setEnabled] = useState(() => new Map(setup.plugins.map((plugin) => [plugin.key, plugin.enabled])));
  const [busy, setBusy] = useState(() => new Set<string>());
  const [error, setError] = useState<string | null>(null);
  const toggle = (key: string, on: boolean): void => {
    setEnabled((now) => new Map(now).set(key, on));
    setBusy((now) => new Set(now).add(key));
    setError(null);
    api("PUT", at.api("settings", "plugin"), { value: key, enabled: on })
      .then(() => {
        const plugin = setup.plugins.find((candidate) => candidate.key === key);
        if (plugin) plugin.enabled = on;
      })
      .catch((problem) => {
        setEnabled((now) => new Map(now).set(key, !on));
        setError(message(problem));
      })
      .finally(() =>
        setBusy((now) => {
          const next = new Set(now);
          next.delete(key);
          return next;
        }),
      );
  };
  return (
    <>
      {setup.plugins.length === 0 ? (
        <Footnote>{t("agent_none_yet")}</Footnote>
      ) : (
        <Section>
          {setup.plugins.map((plugin) => (
            <label key={plugin.key} className="row row-static switch-row">
              <span className="row-text">
                <span className="row-title">{plugin.name}</span>
                {plugin.marketplace ? <span className="row-detail">{plugin.marketplace}</span> : null}
              </span>
              {busy.has(plugin.key) ? <Spinner size={16} /> : null}
              <input
                className="switch"
                type="checkbox"
                role="switch"
                aria-label={plugin.name}
                checked={enabled.get(plugin.key) ?? false}
                disabled={busy.has(plugin.key)}
                onChange={(event) => toggle(plugin.key, event.target.checked)}
              />
            </label>
          ))}
        </Section>
      )}
      {error ? <Footnote bad>{error}</Footnote> : null}
      <Footnote>{t("agent_saved_to", "settings.json", setup.host)}</Footnote>
    </>
  );
}

