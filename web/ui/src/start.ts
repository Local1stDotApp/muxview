// A new session: what to do, in which folder, and with which permissions,
// model and effort, with Start in the bar, as the apps start one. The agent
// starts in a new Herdr tab; the conversation then takes the form's place
// and sends the message once the agent is at its prompt.

import { api, path } from "./api";
import { attachFiles } from "./attach";
import type { Attacher } from "./attach";
import { busy, h } from "./dom";
import { handOver } from "./handoff";
import { listBack, replaceWith } from "./nav";
import { t } from "./l10n";
import { agentName, effortTitle, modeDetail, modeTitle, modelDetail, modelTitle, savedOptions, saveOptions } from "./options";
import type { StartChoices, StartOptions } from "./options";
import { problem, spinnerRow, topBar } from "./views";
import type { View } from "./views";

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

interface Started { agent: { id: string }; session: string | null }

/** A path under the home folder as "~/…". */
export function shown(path: string, homeFolder: string): string {
  if (path === homeFolder) return "~";
  return path.startsWith(homeFolder + "/") ? "~" + path.slice(homeFolder.length) : path;
}

/** New session; [inFolder] is picked when the page was opened from that folder's project. */
export function newSessionView(hostId: string, kind: string, inFolder: string | null = null): View {
  const listHref = `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`;
  const start = h("button", { class: "primary bar-action", disabled: true }, t("agent_start"));
  const bar = topBar(t("agent_new_session"), listBack(listHref), null, start);
  bar.querySelector(".back")?.setAttribute("aria-label", t("agent_cancel"));
  const body = h("div", { class: "form" }, spinnerRow("Loading…"));
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  let closed = false;
  let attacher: Attacher | null = null;

  function render(form: NewForm): void {
    const kept = savedOptions(hostId, kind);
    const choices = form.choices;
    // Only what this agent offers now; a value it no longer takes is dropped.
    const options: StartOptions = {
      mode: kept.mode && choices.modes.includes(kept.mode) ? kept.mode : null,
      model: kept.model && choices.models.some((m) => m.id === kept.model) ? kept.model : null,
      effort: null,
    };
    const offeredEfforts = (): string[] => choices.efforts[options.model ?? ""] ?? choices.efforts[""] ?? [];
    options.effort = kept.effort && offeredEfforts().includes(kept.effort) ? kept.effort : null;

    const prompt = h("textarea", { class: "prompt", rows: 5, placeholder: t("agent_prompt_placeholder", form.speaker), "aria-label": t("agent_prompt") });
    // As in the box of a running session: files go up and their paths into the message; Start waits for them.
    const files = attachFiles({
      hostId,
      kind,
      field: prompt,
      ready: () => !prompt.disabled,
      changed: (uploading) => (start.disabled = !form.canStart || uploading),
    });
    attacher = files;

    const folder = h("select", { "aria-label": t("agent_project") });
    for (const project of form.projects) folder.appendChild(h("option", { value: project.cwd }, `${project.name} — ${shown(project.cwd, form.homeFolder)}`));
    folder.appendChild(h("option", { value: "" }, `${t("agent_home_folder")} — ${shown(form.homeFolder, form.homeFolder)}`));
    if (inFolder && form.projects.some((known) => known.cwd === inFolder)) folder.value = inFolder;

    function choiceRow(label: string, select: HTMLSelectElement, detail: HTMLElement): HTMLElement {
      return h("div", { class: "field" }, h("label", { class: "field-row" }, h("span", null, label), select), detail);
    }

    function fill(select: HTMLSelectElement, values: string[], current: string | null | undefined, title: (value: string | null) => string): void {
      select.replaceChildren(
        h("option", { value: "" }, title(null)),
        ...values.map((value) => h("option", { value, selected: value === current }, title(value))),
      );
      select.value = current ?? "";
    }

    const modeSelect = h("select", { "aria-label": t("agent_permissions") });
    const modeNote = h("div", { class: "field-detail" });
    fill(modeSelect, choices.modes, options.mode, (value) => modeTitle(value));
    const modelSelect = h("select", { "aria-label": t("agent_model") });
    const modelNote = h("div", { class: "field-detail" });
    fill(modelSelect, choices.models.map((m) => m.id), options.model, (value) => modelTitle(value, kind, choices.models));
    const effortSelect = h("select", { "aria-label": t("agent_effort") });
    const effortNote = h("div", { class: "field-detail" });

    function notes(): void {
      modeNote.textContent = modeDetail(options.mode, kind) ?? "";
      modelNote.textContent = modelDetail(options.model, kind, choices.models) ?? "";
      effortNote.textContent = options.effort ? "" : modeDetail(null, kind) ?? "";
    }
    function efforts(): void {
      // Codex's and Grok Build's models each take their own efforts.
      if (options.effort && !offeredEfforts().includes(options.effort)) options.effort = null;
      fill(effortSelect, offeredEfforts(), options.effort, (value) => effortTitle(value));
    }
    efforts();
    notes();
    modeSelect.addEventListener("change", () => { options.mode = modeSelect.value || null; notes(); });
    modelSelect.addEventListener("change", () => { options.model = modelSelect.value || null; efforts(); notes(); });
    effortSelect.addEventListener("change", () => { options.effort = effortSelect.value || null; notes(); });

    const error = h("div", { class: "problem", hidden: true });
    const footnotes = form.herdrSession
      ? [
          h("p", { class: "footnote" }, t("agent_new_note", agentName(kind), form.host, form.herdrSession)),
          // The agent's own /new keeps the tab; idle tabs close by themselves.
          h("p", { class: "footnote" }, t("agent_new_tip_clear")),
        ]
      : [];
    const blocked = form.canStart
      ? null
      : h("div", { class: "problem" }, `${agentName(kind)} cannot start here: Herdr must be installed on the host and the ${agentName(kind)} command must be on the SSH login's PATH.`);

    body.replaceChildren(
      h("div", { class: "prompt-box" }, prompt, h("div", { class: "prompt-tools" }, ...files.controls)),
      h("div", { class: "fields" },
        h("label", { class: "field-row" }, h("span", null, t("agent_project")), folder),
        choiceRow(t("agent_permissions"), modeSelect, modeNote),
        choices.models.length > 0 ? choiceRow(t("agent_model"), modelSelect, modelNote) : null,
        choiceRow(t("agent_effort"), effortSelect, effortNote),
      ),
      error,
      ...(blocked ? [blocked] : []),
      ...footnotes,
    );
    start.disabled = !form.canStart;
    setTimeout(() => prompt.focus(), 0);

    const controls: (HTMLTextAreaElement | HTMLSelectElement | HTMLButtonElement)[] = [prompt, folder, modeSelect, modelSelect, effortSelect, files.controls[0] as HTMLButtonElement];
    start.addEventListener("click", () =>
      void busy(start, async () => {
        error.hidden = true;
        controls.forEach((control) => (control.disabled = true));
        try {
          // Kept as soon as Start is tapped, so Continue uses them too.
          saveOptions(hostId, kind, options);
          const started = await api<Started>("POST", path("hosts", hostId, "agents", kind, "start"), {
            cwd: folder.value || null,
            mode: options.mode,
            model: options.model,
            effort: options.effort,
          });
          // Closed while the agent started: it runs, but is not opened.
          if (closed) return;
          const target = started.session ?? `agent:${started.agent.id}`;
          handOver(`${hostId}/${kind}/${target}`, prompt.value);
          // The session takes the form's place, as in the apps: Back goes where New session was opened.
          replaceWith(`${listHref}/${encodeURIComponent(target)}`);
        } catch (failure) {
          controls.forEach((control) => (control.disabled = false));
          error.textContent = failure instanceof Error ? failure.message : String(failure);
          error.hidden = false;
        }
      }),
    );
  }

  void (async () => {
    try {
      const form = await api<NewForm>("GET", path("hosts", hostId, "agents", kind, "new") + (inFolder ? `?project=${encodeURIComponent(inFolder)}` : ""));
      if (closed) return;
      document.title = `${t("agent_new_session")} · ${form.home.name} · Muxview`;
      render(form);
    } catch (failure) {
      body.replaceChildren(problem(failure));
    }
  })();

  return {
    el,
    close() {
      closed = true;
      attacher?.dispose();
    },
  };
}
