// What a conversation's bar says of it: its title's line under the title.

import type { ReactNode } from "react";
import { t } from "../../core/l10n";
import { statusWord } from "../../ui/kit";
import type { ConversationController } from "./controller";

/** The model, effort and mode the session runs, after the agent's state; before anything was read, where it stands. */
export function subtitleOf(c: ConversationController): ReactNode {
  if (c.connection === "reconnecting") return <span className="subtitle-text">{t("agent_web_reconnecting")}</span>;
  if (!c.head && !c.noLog) return <span className="subtitle-text">{t("agent_web_connecting")}</span>;
  const live = c.live;
  let chip: { word: string; tone: string } | null = null;
  if (live) {
    chip = c.running()
      ? { word: statusWord(live.status), tone: live.status ?? "idle" }
      : { word: t(({ running: "agent_web_not_running", stopped: "agent_web_not_running", missing: "agent_web_history_only", off: "agent_web_history_only" } as Record<string, string>)[live.herdr] ?? "agent_web_herdr_unreachable"), tone: "off" };
  }
  const settings = c.switcher.subtitle() ?? "";
  return (
    <>
      {chip ? (
        <span className={`status-chip tone-${chip.tone}`}>
          <span className="live-dot" aria-hidden="true" />
          {chip.word}
        </span>
      ) : null}
      {settings ? <span className="subtitle-text">{settings}</span> : null}
    </>
  );
}
