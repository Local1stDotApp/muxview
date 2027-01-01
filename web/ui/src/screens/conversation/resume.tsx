// The list `/resume` opens: the folder's other sessions, as the agent's own
// picker lists them. The one picked goes on in this conversation's place.

import { useEffect, useRef, useState } from "react";
import { api } from "../../core/api";
import type { Session } from "../../core/api";
import { t } from "../../core/l10n";
import { agentHref } from "../../app/router";
import { Empty, InlineLoading, Problem, useMedia } from "../../ui/kit";
import { Sheet } from "../../ui/overlays";
import { SearchField, SESSIONS_PAGE, SessionRow } from "../agent";
import type { ConversationController } from "./controller";

export function ResumePicker({ c }: { c: ConversationController }) {
  const close = (): void => c.showResume(null);
  return (
    <Sheet open={c.resumeWords !== null} title={t("agent_resume_title")} className="resume-sheet" onDismiss={close} actions={[{ label: t("agent_cancel"), act: close }]}>
      <ResumeList c={c} />
    </Sheet>
  );
}

function ResumeList({ c }: { c: ConversationController }) {
  const [field, setField] = useState(c.resumeWords ?? "");
  const [found, setFound] = useState<{ sessions: Session[]; more: boolean } | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [limit, setLimit] = useState(SESSIONS_PAGE);
  const [round, setRound] = useState(0);
  const keyboard = useMedia("(hover: hover) and (pointer: fine)");
  const words = field.trim();
  const stream = c.streamId;

  // The words typed are looked for once the typing pauses; an answer to words since changed is dropped.
  const last = useRef(words);
  useEffect(() => {
    if (!stream) return;
    let live = true;
    const typed = last.current !== words;
    last.current = words;
    const query = new URLSearchParams({ stream, words, limit: String(limit) });
    const timer = window.setTimeout(
      () =>
        void api<{ sessions: Session[]; more: boolean }>("GET", `${c.base}/resume?${query}`).then(
          (answer) => {
            if (!live) return;
            setFound(answer);
            setError(null);
          },
          (failure: unknown) => {
            if (live) setError(failure);
          },
        ),
      typed ? 300 : 0,
    );
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [c, stream, words, limit, round]);

  // The next ones come as the end of the rows scrolls in.
  const more = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = more.current;
    if (!element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setLimit((found?.sessions.length ?? 0) + SESSIONS_PAGE);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [found, error]);

  return (
    <>
      <SearchField
        value={field}
        sticky={false}
        autoFocus={keyboard}
        onChange={(value) => {
          setField(value);
          if (value.trim() === words) return;
          setFound(null);
          setError(null);
          setLimit(SESSIONS_PAGE);
        }}
      />
      {c.resumeProblem ? (
        <div className="inline-problem" role="alert">
          {c.resumeProblem}
        </div>
      ) : null}
      <div className="folder-rows resume-rows" aria-busy={c.resuming || undefined}>
        {found && found.sessions.length > 0 ? (
          <div className="list-rows">
            {found.sessions.map((session) => (
              <SessionRow key={session.id} session={session} home={agentHref(c.hostId, c.kind)} withProject={false} busy={c.goingTo === session.id} onPick={() => void c.goBackTo(session.id)} />
            ))}
          </div>
        ) : null}
        {error ? (
          <Problem
            error={error}
            retry={() => {
              setError(null);
              setRound((value) => value + 1);
            }}
          />
        ) : !found ? (
          <InlineLoading label={t("agent_web_reading_sessions")} />
        ) : found.more ? (
          <div ref={more}>
            <InlineLoading label={t("agent_sessions_loading_more")} />
          </div>
        ) : found.sessions.length === 0 ? (
          <Empty>{t(words ? "agent_search_none" : "agent_resume_none")}</Empty>
        ) : null}
      </div>
    </>
  );
}
