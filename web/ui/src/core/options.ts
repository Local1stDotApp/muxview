// Start options: the permissions, model, effort and Ultracode a new agent
// process gets on its command line, as the apps offer them. The page keeps
// the ones last picked for each host and agent; Continue uses them too.

import { t } from "./l10n";

export interface StartOptions { mode?: string | null; model?: string | null; effort?: string | null; ultracode?: boolean }

/** A Codex or Grok Build model carries the name and summary from the list the agent keeps. */
export interface ModelChoice { id: string; title?: string; detail?: string | null }

/** [ultracode]: whether the agent has it. Only Claude Code does; a server of the version before doesn't say. */
export interface StartChoices { modes: string[]; models: ModelChoice[]; efforts: Record<string, string[]>; ultracode?: boolean }

const storageKey = (host: string, kind: string): string => `muxview.start.${host}.${kind}`;

export function savedOptions(host: string, kind: string): StartOptions {
  try {
    const value = JSON.parse(localStorage.getItem(storageKey(host, kind)) ?? "{}");
    return typeof value === "object" && value ? value : {};
  } catch {
    return {};
  }
}

export function saveOptions(host: string, kind: string, options: StartOptions): void {
  try {
    localStorage.setItem(storageKey(host, kind), JSON.stringify(options));
  } catch {
    // A browser that keeps nothing starts with the agent's own settings next time.
  }
}

const agentNames: Record<string, string> = { claude: "Claude Code", codex: "Codex", grok: "Grok Build", agy: "Antigravity CLI" };

export function agentName(kind: string): string {
  return agentNames[kind] ?? kind;
}

const speakerNames: Record<string, string> = { claude: "Claude", codex: "Codex", grok: "Grok", agy: "Antigravity" };

/** Who speaks in the agent's conversations, as the apps name it in the message box; not translated. */
export function speakerName(kind: string): string {
  return speakerNames[kind] ?? agentName(kind);
}

const modeTitles: Record<string, string> = {
  "on-request": "agent_codex_preset_ask",
  "approve-for-me": "agent_codex_preset_approve_for_me",
  "full-access": "agent_codex_preset_full_access",
  "read-only": "agent_codex_preset_read_only",
  default: "agent_mode_default",
  acceptEdits: "agent_mode_acceptEdits",
  plan: "agent_mode_plan",
  auto: "agent_mode_auto",
  bypassPermissions: "agent_mode_bypassPermissions",
};

export function modeTitle(mode: string | null | undefined): string {
  if (!mode) return t("agent_mode_unset");
  const key = modeTitles[mode];
  return key ? t(key) : mode;
}

export function unsetDetail(kind: string): string {
  return kind === "claude" ? t("agent_mode_unset_detail") : t("agent_unset_detail", agentName(kind));
}

export function modeDetail(mode: string | null | undefined, kind: string): string | null {
  if (!mode) return unsetDetail(kind);
  // The Antigravity CLI's auto mode asks for less than Claude Code's.
  if (kind === "agy" && mode === "auto") return t("agent_mode_auto_agy_detail");
  const key = modeTitles[mode];
  return key ? t(`${key}_detail`) : null;
}

const efforts = ["low", "medium", "high", "xhigh", "max", "ultra"];

export function effortTitle(effort: string | null | undefined): string {
  if (!effort) return t("agent_mode_unset");
  if (efforts.includes(effort)) return t(`agent_effort_${effort}`);
  // A level the agent has and this page does not name ("minimal"): as the agent writes it.
  return effort.charAt(0).toUpperCase() + effort.slice(1);
}

// Product names; not translated.
const claudeModels: Record<string, string> = { opus: "Opus", sonnet: "Sonnet", haiku: "Haiku", fable: "Fable" };

/** "Opus" for `opus`, "GPT-6-Luna" for `gpt-6-luna` when the list is not at hand. */
export function modelTitle(model: string | null | undefined, kind: string, choices?: ModelChoice[]): string {
  if (!model) return t("agent_mode_unset");
  const listed = choices?.find((choice) => choice.id === model);
  if (listed?.title) return listed.title;
  if (kind === "codex" || kind === "grok") {
    return model.split("-").map((part) => (part.toLowerCase() === "gpt" ? "GPT" : part.charAt(0).toUpperCase() + part.slice(1))).join("-");
  }
  if (model === "opusplan") return t("agent_model_opusplan");
  return claudeModels[model] ?? model;
}

export function modelDetail(model: string | null | undefined, kind: string, choices?: ModelChoice[]): string | null {
  if (!model) return unsetDetail(kind);
  const listed = choices?.find((choice) => choice.id === model);
  if (listed?.title) return listed.detail ?? null;
  return model === "opusplan" ? t("agent_model_opusplan_detail") : null;
}

/** "Bypass permissions · Effort: Max · Ultracode", or null when nothing is added. */
export function startSummary(options: StartOptions, kind: string, choices?: ModelChoice[]): string | null {
  const parts = [
    options.mode ? modeTitle(options.mode) : null,
    options.model ? modelTitle(options.model, kind, choices) : null,
    options.effort ? t("agent_effort_value", effortTitle(options.effort)) : null,
    options.ultracode ? t("agent_ultracode") : null,
  ].filter((part): part is string => Boolean(part));
  return parts.length > 0 ? parts.join(" · ") : null;
}
