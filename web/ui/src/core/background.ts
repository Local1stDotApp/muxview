// The block under the conversation: what the agent still runs in the
// background, a row each, as the apps list it. This is what the rows say; the
// page draws them.

import type { Background, Workflow } from "./api";
import { t } from "./l10n";

export interface BackgroundRow {
  /** Its own for as long as it shows, so that a workflow's bar goes on from where it was. */
  key: string;
  /** What it is of; several agents or workflows may share a name. */
  of: string;
  /** Its words, with " · " between them. */
  parts: string[];
  /** A workflow: how it stands, and how far its bar goes. */
  workflow?: Pick<Workflow, "state" | "percent">;
}

let lastKey = 0;

/** "33m 25s · ↓ 31.2k tokens" as its figures, each of which stays whole where the row wraps. */
const figures = (stats: string | null | undefined): string[] => (stats ?? "").split(" · ").map((figure) => figure.replaceAll(" ", "\u00a0"));

/** The rows for [work]. Those still there keep the keys they had in [before], the rows shown until now. */
export function backgroundRows(work: Background | null, kind: string, before: BackgroundRow[] = []): BackgroundRow[] {
  const rows: BackgroundRow[] = [];
  if (!work) return rows;
  const left = [...before];
  const add = (of: string, parts: (string | null | undefined)[], workflow?: BackgroundRow["workflow"]): void => {
    // The next of that name, past those that had ended and are gone: none of them runs again.
    const goesOn = (row: BackgroundRow): boolean => !row.workflow || row.workflow.state === "running" || row.workflow.state === workflow?.state;
    const index = left.findIndex((row) => row.of === of && goesOn(row));
    const key = index < 0 ? `${of} ${++lastKey}` : left.splice(index, 1)[0].key;
    rows.push({ key, of, parts: parts.filter((part): part is string => Boolean(part)), workflow });
  };
  for (const agent of work.agents ?? []) add(`agent ${agent.name}`, [agent.name, agent.activity, ...figures(agent.stats ?? agent.elapsed)]);
  if (work.moreAgents) add("more", [t("agent_background_more_agents", work.moreAgents)]);
  for (const { name, state, percent, stats } of work.workflows ?? []) add(`workflow ${name}`, [name, ...figures(stats)], { state, percent });
  const count = t("agent_background_shells", work.shells);
  if (kind === "codex") {
    // Codex's `/ps` names them; until it has, how to ask.
    add("shells", [count, work.commands?.join(", ")]);
    if (!work.commands) add("hint", [t("agent_codex_background_hint")]);
  } else if (work.shells > 0) {
    add("shells", [count, work.titles?.join(", ")]);
  }
  return rows;
}

/** The whole block as a screen reader says it; a workflow that ended says so after its name, as its bar's colour does. */
export function backgroundSpoken(rows: BackgroundRow[]): string {
  const said = rows.map(({ parts: [name, ...rest], workflow }) => {
    const ended = workflow?.state === "completed" ? t("agent_finished") : workflow?.state === "failed" ? t("agent_background_trouble") : null;
    return [name, ended, ...rest].filter(Boolean).join(", ");
  });
  return [t("agent_background"), ...said].join(". ").replaceAll(" · ", ", ").replaceAll("\u00a0", " ");
}
