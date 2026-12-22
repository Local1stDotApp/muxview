// The page a swipe of the message box brings in. It is drawn as the
// conversation it becomes, bar and box included, so nothing on it changes
// when it takes over; no part of it does anything meanwhile.

import { useLayoutEffect, useRef } from "react";
import type { CSSProperties, RefObject } from "react";
import { t } from "../../core/l10n";
import { openKey } from "../../core/open";
import { speakerName } from "../../core/options";
import { Bar } from "../../ui/kit";
import { ArrowUpIcon, BackIcon, ChevronDownIcon, MoreIcon, PaperclipIcon, PreviousMessageIcon, StopIcon } from "../../ui/icons";
import { OpenDots, OpenPicture, nameOf } from "../open";
import type { Peek } from "../open";
import { ContinueButton, LivePanel, WorkingRow } from "./composer";
import type { ConversationController } from "./controller";
import { subtitleOf } from "./heading";
import { keptAt } from "./kept";

export function OpenPeek({ peek, ref }: { peek: Peek; ref: RefObject<HTMLDivElement | null> }) {
  const dir = document.documentElement.dir === "rtl" ? -1 : 1;
  const from = `${peek.step * dir * 100}%`;
  const key = openKey(peek.one);
  // Not read since a reload: its name alone, and what it says once it is there.
  const c = keptAt(key);
  const page = useRef<HTMLDivElement>(null);
  // It ends over its box as the page does, and one left in the middle comes in there.
  useLayoutEffect(() => {
    const picture = page.current;
    const box = picture?.parentElement?.querySelector<HTMLElement>(":scope > .composer");
    if (!c || !picture || !box) return;
    const room = box.offsetHeight + 20;
    picture.style.paddingBottom = `${room}px`;
    const shown = (c.leftFromEnd ?? 0) + room;
    const under = shown - window.innerHeight;
    if (under > 0 && picture.offsetHeight >= shown) picture.style.bottom = `${-under}px`;
  }, [c]);
  return (
    <div className="open-peek" ref={ref} data-from={from} style={{ transform: `translateX(${from})` } as CSSProperties} aria-hidden="true" inert>
      <OpenPicture one={peek.one} ref={page} rows={c?.leftFromEnd ? 120 : 16} foot={c?.running() && c.live?.status === "working" ? <WorkingRow kind={c.kind} working={c.live.working ?? null} at={c.workingAt} /> : null} />
      <Bar
        start={
          <span className="icon-btn icon-btn-plain">
            <BackIcon />
          </span>
        }
        title={
          c?.running() ? (
            <span className="bar-title bar-title-btn">
              <span className="bar-title-text" dir="auto">
                {nameOf(peek.one)}
              </span>
              <ChevronDownIcon size={14} />
            </span>
          ) : (
            nameOf(peek.one)
          )
        }
        subtitle={c ? subtitleOf(c) : <span className="subtitle-text">{t("agent_web_connecting")}</span>}
        under={<OpenDots current={key} />}
        end={
          c ? (
            <>
              {c.mineOffered ? (
                <span className="icon-btn icon-btn-plain">
                  <PreviousMessageIcon />
                </span>
              ) : null}
              {c.switcher.state().showsButton ? (
                <span className="icon-btn icon-btn-plain">
                  <MoreIcon />
                </span>
              ) : null}
            </>
          ) : null
        }
      />
      {c ? <Foot c={c} /> : null}
    </div>
  );
}

function Foot({ c }: { c: ConversationController }) {
  const draft = c.initialDraft();
  const field = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const box = field.current;
    if (box) box.style.height = `${Math.min(box.scrollHeight, Math.round(window.innerHeight * 0.4))}px`;
  }, []);
  const stopping = c.stops(draft);
  return (
    <div className="composer">
      <div className="composer-inner">
        <LivePanel c={c} live={c.live} />
        <div className="box" hidden={!c.typing()}>
          <span className="icon-btn icon-btn-plain attach-btn">
            <PaperclipIcon />
          </span>
          <textarea ref={field} className="box-field" rows={1} dir="auto" readOnly defaultValue={draft} placeholder={t("agent_message", speakerName(c.kind))} />
          <button type="button" className={stopping ? "send-btn stop" : "send-btn"} disabled={c.sendBlocked() || (!stopping && !draft.trim())}>
            {stopping ? <StopIcon /> : <ArrowUpIcon />}
          </button>
        </div>
        {c.canResume() && !c.resumes() ? <ContinueButton c={c} /> : null}
      </div>
    </div>
  );
}
