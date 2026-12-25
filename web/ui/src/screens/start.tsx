// A new session: what to do, in which folder (one the agent has worked in, or
// any other on the host), and with which permissions, model, effort and
// Ultracode, with Start in the bar, as the apps start one. The agent starts in
// a new Herdr tab; the conversation then takes the form's place and sends the
// message once the agent is at its prompt.

import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, path } from "../core/api";
import { handOver } from "../core/handoff";
import { t } from "../core/l10n";
import { listBack, replaceWith } from "../core/nav";
import { agentName, effortTitle, modeDetail, modeTitle, modelDetail, modelTitle, savedOptions, saveOptions } from "../core/options";
import type { StartChoices, StartOptions } from "../core/options";
import { message } from "../core/toast";
import { agentHref } from "../app/router";
import type { Route } from "../app/router";
import { BackButton, Bar, Button, Footnote, Loading, Problem, Screen, useLayout } from "../ui/kit";
import { ChevronDownIcon, FolderIcon } from "../ui/icons";
import { DropOverlay, useAttachments } from "./attach";
import { shownPath } from "./agent";
import { FolderSheet } from "./folders";

interface NewForm {
  home: { name: string; path: string };
  host: string;
  speaker: string;
  canStart: boolean;
  homeFolder: string;
  projects: { name: string; cwd: string }[];
  herdrSession: string | null;
  choices: StartChoices;
}

/** The project menu's last row. No folder's path: those start with "/". */
const OTHER = "other";

interface Started {
  agent: { id: string };
  session: string | null;
}

export function NewSessionScreen({ route }: { route: Extract<Route, { page: "new" }> }) {
  const listHref = agentHref(route.host, route.kind);
  const back = useMemo(() => listBack(listHref), [listHref]);
  const [form, setForm] = useState<NewForm | null>(null);
  const [failure, setFailure] = useState<unknown>(null);
  const [round, setRound] = useState(0);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [options, setOptions] = useState<StartOptions>({ mode: null, model: null, effort: null, ultracode: false });
  const [folder, setFolder] = useState("");
  const [browsing, setBrowsing] = useState(false);
  const prompt = useRef<HTMLTextAreaElement>(null);
  const closed = useRef(false);
  const layout = useLayout();

  useEffect(() => {
    closed.current = false;
    return () => {
      closed.current = true;
    };
  }, []);

  useEffect(() => {
    let live = true;
    setFailure(null);
    api<NewForm>("GET", path("hosts", route.host, "agents", route.kind, "new") + (route.project ? `?project=${encodeURIComponent(route.project)}` : "")).then(
      (found) => {
        if (!live) return;
        document.title = `${t("agent_new_session")} · ${found.home.name} · Muxview`;
        const kept = savedOptions(route.host, route.kind);
        const choices = found.choices;
        // Only what this agent offers now; a value it no longer takes is dropped.
        const next: StartOptions = {
          mode: kept.mode && choices.modes.includes(kept.mode) ? kept.mode : null,
          model: kept.model && choices.models.some((model) => model.id === kept.model) ? kept.model : null,
          effort: null,
          ultracode: Boolean(choices.ultracode && kept.ultracode),
        };
        const efforts = choices.efforts[next.model ?? ""] ?? choices.efforts[""] ?? [];
        next.effort = kept.effort && efforts.includes(kept.effort) ? kept.effort : null;
        setOptions(next);
        setFolder(route.project && found.projects.some((known) => known.cwd === route.project) ? route.project : found.projects[0]?.cwd ?? "");
        setForm(found);
        window.setTimeout(() => prompt.current?.focus(), 0);
      },
      (problem: unknown) => {
        if (live) setFailure(problem);
      },
    );
    return () => {
      live = false;
    };
  }, [route.host, route.kind, route.project, round]);

  // As in the box of a running session: files go up and their paths into the message; Start waits for them.
  const files = useAttachments({ hostId: route.host, kind: route.kind, field: prompt, ready: () => Boolean(form) && !starting, inserted: () => undefined, placement: "bottom start" });

  const offeredEfforts = (choices: StartChoices, model: string | null | undefined): string[] => choices.efforts[model ?? ""] ?? choices.efforts[""] ?? [];

  const start = (): void => {
    if (!form || starting || files.uploading || !form.canStart) return;
    setStarting(true);
    setError(null);
    // Kept as soon as Start is tapped, so Continue uses them too.
    saveOptions(route.host, route.kind, options);
    api<Started>("POST", path("hosts", route.host, "agents", route.kind, "start"), {
      cwd: folder || null,
      mode: options.mode,
      model: options.model,
      effort: options.effort,
      ultracode: options.ultracode,
    })
      .then((started) => {
        // Closed while the agent started: it runs, but is not opened.
        if (closed.current) return;
        const target = started.session ?? `agent:${started.agent.id}`;
        handOver(`${route.host}/${route.kind}/${target}`, prompt.current?.value ?? "");
        // The session takes the form's place, as in the apps: Back goes where New session was opened.
        replaceWith(`${listHref}/${encodeURIComponent(target)}`);
      })
      .catch((problem) => {
        if (closed.current) return;
        setStarting(false);
        setError(message(problem));
      });
  };

  let body: ReactNode;
  if (failure) body = <Problem error={failure} retry={() => setRound((value) => value + 1)} />;
  else if (!form) body = <Loading label={t("agent_loading")} />;
  else {
    const choices = form.choices;
    const efforts = offeredEfforts(choices, options.model);
    body = (
      <div className="form new-form">
        <div className={starting ? "prompt-box disabled" : "prompt-box"}>
          <textarea
            ref={prompt}
            className="prompt"
            rows={5}
            dir="auto"
            disabled={starting}
            placeholder={t("agent_prompt_placeholder", form.speaker)}
            aria-label={t("agent_prompt")}
            onPaste={files.onPaste}
            onKeyDown={(event) => {
              // ⌘Return starts, as a form's main action.
              if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.nativeEvent.isComposing) {
                event.preventDefault();
                start();
              }
            }}
          />
          <div className="prompt-tools">{files.button}</div>
        </div>
        <div className="group">
          <div className="group-rows">
            <SelectRow
              label={t("agent_project")}
              icon={<FolderIcon />}
              value={folder}
              disabled={starting}
              options={[
                // A folder picked from the host, not worked in yet, heads the list.
                ...(folder && !form.projects.some((project) => project.cwd === folder) ? [{ value: folder, title: `${folder.split("/").pop() || "/"} — ${shownPath(folder, form.homeFolder)}` }] : []),
                ...form.projects.map((project) => ({ value: project.cwd, title: `${project.name} — ${shownPath(project.cwd, form.homeFolder)}` })),
                { value: "", title: `${t("agent_home_folder")} — ${shownPath(form.homeFolder, form.homeFolder)}` },
                { value: OTHER, title: t("agent_other_folder") },
              ]}
              onChange={(value) => (value === OTHER ? setBrowsing(true) : setFolder(value))}
            />
            <SelectRow
              label={t("agent_permissions")}
              value={options.mode ?? ""}
              disabled={starting}
              detail={modeDetail(options.mode, route.kind)}
              options={[{ value: "", title: modeTitle(null) }, ...choices.modes.map((mode) => ({ value: mode, title: modeTitle(mode) }))]}
              onChange={(value) => setOptions({ ...options, mode: value || null })}
            />
            {choices.models.length > 0 ? (
              <SelectRow
                label={t("agent_model")}
                value={options.model ?? ""}
                disabled={starting}
                detail={modelDetail(options.model, route.kind, choices.models)}
                options={[{ value: "", title: modelTitle(null, route.kind, choices.models) }, ...choices.models.map((model) => ({ value: model.id, title: modelTitle(model.id, route.kind, choices.models) }))]}
                onChange={(value) => {
                  const model = value || null;
                  // Codex's and Grok Build's models each take their own efforts.
                  const effort = options.effort && offeredEfforts(choices, model).includes(options.effort) ? options.effort : null;
                  setOptions({ ...options, model, effort });
                }}
              />
            ) : null}
            <SelectRow
              label={t("agent_effort")}
              value={options.effort ?? ""}
              disabled={starting}
              detail={options.effort ? null : modeDetail(null, route.kind)}
              options={[{ value: "", title: effortTitle(null) }, ...efforts.map((effort) => ({ value: effort, title: effortTitle(effort) }))]}
              onChange={(value) => setOptions({ ...options, effort: value || null })}
            />
            {choices.ultracode ? (
              <label className={starting ? "row row-static switch-row disabled" : "row row-static switch-row"}>
                <span className="row-text">
                  <span className="row-title">{t("agent_ultracode")}</span>
                  <span className="row-detail" id="ultracode-detail">
                    {t("agent_ultracode_detail")}
                  </span>
                </span>
                <input
                  className="switch"
                  type="checkbox"
                  role="switch"
                  aria-label={t("agent_ultracode")}
                  aria-describedby="ultracode-detail"
                  checked={Boolean(options.ultracode)}
                  disabled={starting}
                  onChange={(event) => setOptions({ ...options, ultracode: event.target.checked })}
                />
              </label>
            ) : null}
          </div>
        </div>
        {error ? <Footnote bad>{error}</Footnote> : null}
        {form.canStart ? null : <div className="inline-problem">{t("agent_web_cannot_start", agentName(route.kind))}</div>}
        {form.herdrSession ? (
          <>
            <Footnote>{t("agent_new_note", agentName(route.kind), form.host, form.herdrSession)}</Footnote>
            {/* The agent's own /new keeps the tab; idle tabs close by themselves. */}
            <Footnote>{t("agent_new_tip_clear")}</Footnote>
          </>
        ) : null}
        <DropOverlay shown={files.dragging} />
        <FolderSheet
          open={browsing}
          host={route.host}
          kind={route.kind}
          // From beside the folder selected.
          start={folder ? folder.slice(0, folder.lastIndexOf("/")) || "/" : form.homeFolder}
          onPick={(picked) => {
            setFolder(picked === form.homeFolder ? "" : picked);
            setBrowsing(false);
          }}
          onDismiss={() => setBrowsing(false)}
        />
      </div>
    );
  }

  return (
    <Screen
      className="new-screen"
      bar={
        <Bar
          start={<BackButton href={back} label={t("agent_cancel")} />}
          title={t("agent_new_session")}
          subtitle={form?.home.name}
          end={
            <Button variant="primary" size="sm" busy={starting} disabled={!form || !form.canStart || files.uploading} onClick={start} className="bar-action">
              {t("agent_start")}
            </Button>
          }
        />
      }
    >
      <div className={layout.sidebar ? "page-column wide-pane" : "page-column"}>{body}</div>
    </Screen>
  );
}

/** A setting as a row: its name, and its value with the platform's own picker over a native select. */
function SelectRow({
  label,
  value,
  options,
  onChange,
  detail,
  icon,
  disabled,
}: {
  label: string;
  value: string;
  options: { value: string; title: string }[];
  onChange: (value: string) => void;
  detail?: string | null;
  icon?: ReactNode;
  disabled?: boolean;
}) {
  const shown = options.find((option) => option.value === value)?.title ?? "";
  return (
    <label className={disabled ? "row select-row disabled" : "row select-row"}>
      {icon ? <span className="row-leading muted">{icon}</span> : null}
      <span className="row-text">
        <span className="row-title">{label}</span>
        {detail ? <span className="row-detail">{detail}</span> : null}
      </span>
      <span className="select-value">
        <span className="select-shown">{shown}</span>
        <ChevronDownIcon />
      </span>
      <select className="select-native" value={value} disabled={disabled} aria-label={label} onChange={(event) => onChange(event.target.value)}>
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.title}
          </option>
        ))}
      </select>
    </label>
  );
}
