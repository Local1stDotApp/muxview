// One conversation, followed live: the log's rows, what was typed and is on
// its way, the agent at work, and the composer floating over the foot.

import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { CSSProperties, ReactNode, Ref, RefObject } from "react";
import { DialogTrigger, Button as AriaButton, Dialog } from "react-aria-components";
import { api } from "../../core/api";
import { backgroundSpoken } from "../../core/background";
import type { BackgroundRow } from "../../core/background";
import { t } from "../../core/l10n";
import { listBack } from "../../core/nav";
import { showing } from "../../core/open";
import { agentName } from "../../core/options";
import type { SwitchDialog } from "../../core/switcher";
import { message } from "../../core/toast";
import { agentHref } from "../../app/router";
import type { Route } from "../../app/router";
import { arrive, BackButton, Bar, Empty, Loading, Problem, Screen, Spinner, useBusy } from "../../ui/kit";
import { MenuButton, Popup, Sheet } from "../../ui/overlays";
import type { MenuRow } from "../../ui/overlays";
import { ArrowDownIcon, CheckIcon, ChevronDownIcon, ExclamationIcon, MoreIcon, PreviousMessageIcon } from "../../ui/icons";
import { Composer, WorkingRow, keepFocus } from "./composer";
import { OpenDots, useOpen, useOpenSwipe } from "../open";
import { followsViewport } from "./controller";
import type { ConversationController } from "./controller";
import { subtitleOf } from "./heading";
import { conversationAt, keepConversation, onScreen } from "./kept";
import { OpenPeek } from "./peek";
import { ResumePicker } from "./resume";
import { Row, openedOf } from "./rows";

const outgoingWords: Record<string, string> = {
  waiting: "agent_message_sending",
  sending: "agent_message_sending",
  sent: "agent_message_sent",
  queued: "agent_message_queued",
};

export function ConversationScreen({ route }: { route: Extract<Route, { page: "conversation" }> }) {
  const c = useMemo(() => conversationAt(route.host, route.kind, route.session, route.find), [route.host, route.kind, route.session, route.find]);
  useSyncExternalStore(c.subscribe, c.snapshot);
  const switchState = useSyncExternalStore(c.switcher.subscribe, c.switcher.state);
  const home = agentHref(route.host, route.kind);
  const back = useMemo(() => listBack(home), [home]);

  const barRef = useRef<HTMLElement | null>(null);
  const rowsRef = useRef<HTMLDivElement>(null);
  const outgoingRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLDivElement>(null);
  const composerRef = useRef<HTMLDivElement>(null);
  const jumpRef = useRef<HTMLButtonElement>(null);
  const jumpsRef = useRef<HTMLDivElement>(null);
  const mineRef = useRef<HTMLButtonElement>(null);
  const titleRef = useRef<HTMLSpanElement>(null);
  const earlierRef = useRef<HTMLElement>(null);
  const follows = useMemo(followsViewport, []);
  // iOS: a field of this screen has the keyboard, so the screen follows the visual viewport.
  const [typing, setTyping] = useState(false);

  useEffect(() => {
    showing({ host: c.hostId, kind: c.kind, session: c.draftId }, c.hostName);
    c.start();
    onScreen(c);
    return () => {
      onScreen(null);
      c.rest();
      keepConversation(c);
    };
  }, [c]);
  // Before the page's boxes go: where the reader was.
  useLayoutEffect(() => () => c.leave(), [c]);

  const several = useOpen().length > 1;
  const [peek, peekRef] = useOpenSwipe(composerRef, route, c.openKey, several && !typing);

  // iOS: while a field of the conversation has the keyboard, the page holds still and the conversation scrolls inside its screen.
  useEffect(() => {
    if (!follows) return;
    const screen = (): Element | null => mainRef.current?.closest(".screen") ?? null;
    const isField = (element: EventTarget | null): element is HTMLElement =>
      element instanceof HTMLTextAreaElement || (element instanceof HTMLInputElement && !["checkbox", "radio", "button", "submit", "reset", "file", "range", "color"].includes(element.type));
    const ours = (element: EventTarget | null): boolean => isField(element) && Boolean(screen()?.contains(element));
    let waiting: (() => void) | null = null;
    const focused = (event: FocusEvent): void => {
      if (!ours(event.target)) return;
      waiting?.();
      waiting = null;
      c.willType();
      setTyping(true);
    };
    const left = (event: FocusEvent): void => {
      // From one of its fields to another, it stays.
      if (!ours(event.target) || ours(event.relatedTarget)) return;
      waiting?.();
      waiting = c.afterKeyboard(() => {
        waiting = null;
        c.willStopTyping();
        setTyping(false);
      });
    };
    document.addEventListener("focusin", focused);
    document.addEventListener("focusout", left);
    return () => {
      waiting?.();
      document.removeEventListener("focusin", focused);
      document.removeEventListener("focusout", left);
    };
  }, [c, follows]);

  // The class is on the screen now: carry the conversation's place across. Let go before the next page restores its place.
  useLayoutEffect(() => {
    if (!typing) return;
    const html = document.documentElement;
    html.classList.add("vv-lock");
    c.followKeyboard(true, mainRef.current?.closest<HTMLElement>(".screen") ?? null);
    return () => {
      html.classList.remove("vv-lock");
      c.followKeyboard(false, null);
    };
  }, [c, typing]);

  useLayoutEffect(() => {
    barRef.current = mainRef.current?.closest(".screen")?.querySelector<HTMLElement>(".bar") ?? null;
    c.attach({ bar: barRef.current, rows: rowsRef.current, outgoing: outgoingRef.current, main: mainRef.current, composer: composerRef.current, jump: jumpRef.current, jumps: jumpsRef.current, mine: mineRef.current, title: titleRef.current });
  });

  // After every drawing: the reader's place, and Find's marks.
  useLayoutEffect(() => {
    c.drawn();
  });

  // The conversation grows as rows arrive, as a row opens or as the working line changes; the composer as a dialog or a long message comes.
  useEffect(() => {
    const fit = new ResizeObserver(() => c.place());
    // Its border box: the safe area at its foot changes its padding alone, as
    // the keyboard or the browser's edge-to-edge mode comes and goes.
    if (composerRef.current) fit.observe(composerRef.current, { box: "border-box" });
    const grows = new ResizeObserver(() => c.settle());
    if (mainRef.current) grows.observe(mainRef.current);
    c.place();
    return () => {
      fit.disconnect();
      grows.disconnect();
    };
  }, [c]);

  // Near the top, earlier text loads by itself once its row has stayed in view a moment.
  const hasEarlier = Boolean(c.head?.earlier);
  useEffect(() => {
    const element = earlierRef.current;
    if (!element) return;
    const watch = new IntersectionObserver((entries) => c.setEarlierInView(entries.some((entry) => entry.isIntersecting)));
    watch.observe(element);
    return () => {
      watch.disconnect();
      c.setEarlierInView(false);
    };
  }, [c, hasEarlier, c.earlierFailed]);

  const live = c.live;
  const running = c.running();
  const head = c.head;
  const title = head?.title ?? t("agent_web_conversation");

  // What the composer offers comes with what was read: it waits unseen and
  // fades in with the rows. Drawn at once, it came over an empty page before
  // the rows, and the page showed twice; shown beside the spinner when the
  // agent's state came before its log, it went away and faded in again.
  const read = Boolean(head) || c.noLog || Boolean(c.problem);
  const wasRead = useRef(read);
  useLayoutEffect(() => {
    const composer = composerRef.current;
    if (!composer) return;
    composer.classList.toggle("unread", !read);
    if (read && !wasRead.current) arrive(composer);
    wasRead.current = read;
  }, [read]);

  const mirror = c.mirrorShown();
  const outgoing = [
    ...(head?.queued ?? []).map((text) => ({ text, state: "queued" })),
    ...c.outbox.map((entry) => ({ text: entry.text, state: entry.state as string })),
    ...c.local.map((entry) => ({ text: entry.text, state: "sending" })),
  ];
  const working = running && live?.status === "working";
  const background = running ? c.background : [];

  let status: ReactNode = null;
  if (c.problem) status = <Problem error={c.problem} />;
  else if (!head && !c.noLog) status = <Loading label={t("agent_loading_log")} />;
  else if (!mirror && outgoing.length === 0 && c.items.length === 0) status = <Empty>{c.noLog ? t("agent_web_no_log_yet") : t("agent_web_nothing_yet")}</Empty>;

  const menuRows: (MenuRow | "divider")[] = switchState.menu.map((entry) =>
    entry === "divider"
      ? "divider"
      : { title: entry.title, detail: entry.detail, value: entry.value, checked: entry.checked, disabled: entry.disabled, more: entry.more, stays: entry.stays, back: entry.back, act: entry.act },
  );

  return (
    <Screen
      className={typing ? "conversation-screen vv" : "conversation-screen"}
      bar={
        <Bar
          start={<BackButton href={back} />}
          title={<StatusTitle c={c} title={title} running={running} titleRef={titleRef} />}
          subtitle={subtitleOf(c)}
          under={<OpenDots current={c.openKey} />}
          end={
            <>
              {/* Before More: the button to their previous message. The controller turns it off where it has nowhere to go; it stays, so the title does not move. */}
              {c.mineOffered ? (
                <button
                  type="button"
                  ref={mineRef}
                  className="icon-btn icon-btn-plain"
                  aria-label={t("agent_jump_to_your_message")}
                  title={t("agent_jump_to_your_message")}
                  aria-busy={c.mineBusy || undefined}
                  {...keepFocus}
                  onClick={() => c.seekMine()}
                >
                  {c.mineBusy ? <Spinner size={18} /> : <PreviousMessageIcon />}
                </button>
              ) : null}
              {switchState.showsButton ? (
                <MenuButton
                  label={switchState.switching ? t("agent_switching") : t("agent_more")}
                  trigger={<MoreIcon />}
                  rows={menuRows}
                  busy={switchState.switching}
                  open={switchState.menuOpen}
                  onOpenChange={(open) => c.switcher.toggleMenu(open)}
                  className="more-menu"
                />
              ) : null}
            </>
          }
        />
      }
      after={
        <>
          {/* The jump to the end, over the composer at its trailing edge once the reader is a little way up. Classes stay as drawn: the controller shows it and places it. */}
          <div className="jumps" ref={jumpsRef}>
            <button type="button" ref={jumpRef} className="jump" aria-label={t("agent_jump_to_latest")} title={t("agent_jump_to_latest")} {...keepFocus} onClick={() => c.jumpToEnd()}>
              <ArrowDownIcon />
            </button>
          </div>
          <Composer c={c} composerRef={composerRef} />
          {peek ? <OpenPeek peek={peek} ref={peekRef} /> : null}
          <SwitchDialogs dialog={switchState.dialog} />
          <ResumePicker c={c} />
        </>
      }
    >
      <div className="conversation" ref={mainRef}>
        <div className="conversation-column">
          {hasEarlier ? (
            c.earlierFailed ? (
              <button type="button" ref={earlierRef as Ref<HTMLButtonElement>} className="earlier" onClick={() => c.loadEarlier(true)}>
                <span>{t("agent_transcript_earlier_failed")}</span>
              </button>
            ) : (
              // It reads as it comes into view, as in the apps, so it says so from the start.
              <div ref={earlierRef as Ref<HTMLDivElement>} className="earlier" role="status">
                <Spinner size={14} />
                <span>{t("agent_transcript_loading_earlier")}</span>
              </div>
            )
          ) : null}
          <div className="rows" ref={rowsRef}>
            {c.items.map((item, index) => {
              const key = c.keys[index];
              return <Row key={key} item={item} rowKey={key} opened={openedOf(c.open, key)} toggle={c.toggle} />;
            })}
          </div>
          {mirror ? <ScreenMirror c={c} /> : null}
          <div className="rows outgoing" ref={outgoingRef} hidden={mirror}>
            {outgoing.map((entry, index) => (
              <div key={index} className={`row user ${entry.state}`}>
                <div className="bubble" dir="auto">
                  {entry.text}
                </div>
                <div className="meta">{outgoingWords[entry.state] ? t(outgoingWords[entry.state]) : entry.state}</div>
              </div>
            ))}
          </div>
          {working ? <WorkingRow kind={route.kind} working={live?.working ?? null} at={c.workingAt} /> : null}
          {background.length > 0 ? <BackgroundWork rows={background} /> : null}
          {status}
        </div>
      </div>
    </Screen>
  );
}

/**
 * What the agent still runs in the background, as the apps list it under the
 * conversation. It is read again every 2 seconds or so while the times tick
 * on: each row keeps its place, and a workflow's bar moves on from where it
 * was. A screen reader hears the block as one text.
 */
function BackgroundWork({ rows }: { rows: BackgroundRow[] }) {
  return (
    <div className="row background-work">
      <div className="background-spoken">{backgroundSpoken(rows)}</div>
      <div aria-hidden="true">
        <div className="background-title">{t("agent_background")}</div>
        {rows.map(({ key, parts, workflow }) => (
          <div key={key} className="background-line">
            {/* Each part in its own direction: an English name in an Arabic page. A dot stays on the line of the part before it. */}
            {parts.map((part, index) => (
              <Fragment key={index}>
                {index > 0 ? "\u00a0· " : null}
                <bdi>{part}</bdi>
              </Fragment>
            ))}
            {workflow ? (
              <>
                {workflow.state === "running" ? null : (
                  // On the line's last word's line, wherever that wraps.
                  <span className={`background-mark is-${workflow.state}`}>{"\u00a0"}{workflow.state === "completed" ? <CheckIcon /> : <ExclamationIcon />}</span>
                )}
                <progress className={`background-bar is-${workflow.state}`} max={100} value={workflow.percent} />
              </>
            ) : null}
          </div>
        ))}
      </div>
    </div>
  );
}

/**
 * The title of a running session, as in the apps: a tap shows what its
 * terminal shows around the input box (Claude Code's status line and mode,
 * Codex's footer), or its last lines while a dialog or a menu is in the box's
 * place, read when it opens and every 2 seconds while it is open.
 */
function StatusTitle({ c, title, running, titleRef }: { c: ConversationController; title: string; running: boolean; titleRef: RefObject<HTMLSpanElement | null> }) {
  if (!running) {
    return (
      // The title's own direction places the ellipsis: an English title in an Arabic page is cut at its end.
      <h1 className="bar-title" dir="auto">
        <span ref={titleRef}>{title}</span>
      </h1>
    );
  }
  return <StatusMenu c={c} title={title} titleRef={titleRef} />;
}

/** The title while the session runs. It goes when that ends, and is closed when it comes back. */
function StatusMenu({ c, title, titleRef }: { c: ConversationController; title: string; titleRef: RefObject<HTMLSpanElement | null> }) {
  const [open, setOpen] = useState(false);
  return (
    <DialogTrigger isOpen={open} onOpenChange={setOpen}>
      <AriaButton className="bar-title bar-title-btn" aria-label={`${title} · ${t("agent_terminal_status")}`}>
        <span ref={titleRef} className="bar-title-text" dir="auto">
          {title}
        </span>
        <ChevronDownIcon size={14} />
      </AriaButton>
      {/* It opens under the subtitle, so the line it explains stays in sight. */}
      <Popup className="status-popover" placement="bottom" offset={30}>
        <Dialog className="status-dialog" aria-label={t("agent_terminal_status")}>
          <StatusLines base={c.base} />
        </Dialog>
      </Popup>
    </DialogTrigger>
  );
}

function StatusLines({ base }: { base: string }) {
  const [lines, setLines] = useState<string[] | null>(null);
  /** Why nothing could be read yet. */
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let open = true;
    let timer = 0;
    const look = async (): Promise<void> => {
      try {
        const answer = await api<{ lines: string[] | null }>("GET", `${base}/status-lines`);
        // None from a server of the version before while a dialog is up.
        if (open) setLines((before) => answer.lines ?? before ?? []);
      } catch (error) {
        // What was read last stays.
        if (open) setProblem(message(error));
      }
      if (!open) return;
      timer = window.setTimeout(() => void look(), 2_000);
    };
    void look();
    return () => {
      open = false;
      window.clearTimeout(timer);
    };
  }, [base]);
  if (lines?.length) {
    return (
      <div className="status-lines">
        {lines.map((line, index) => (
          <StatusLine key={index} line={line} />
        ))}
      </div>
    );
  }
  if (lines) return <p className="status-note">{t("agent_terminal_blank")}</p>;
  if (problem) return <p className="status-note">{problem}</p>;
  return <Spinner size={18} />;
}

/**
 * A line of the terminal, whole however narrow the window: it goes on under
 * its own words, once the spaces that set its columns apart have shrunk.
 */
function StatusLine({ line }: { line: string }) {
  const words = line.trimStart();
  const indent = line.length - words.length;
  return (
    <div className="status-line" style={{ "--indent": `${indent + 2}ch`, "--columns": line.length } as CSSProperties}>
      {line.slice(0, indent)}
      {words.split(/( {3,})/).map((part, index) =>
        index % 2 === 1 ? (
          <span key={index} className="status-gap" style={{ "--gap": part.length } as CSSProperties}>
            {part}
          </span>
        ) : (
          // An arrow stays on its number's line: "↓ 4.0k tokens".
          part.replace(/([↑↓]) /g, "$1\u00a0")
        ),
      )}
    </div>
  );
}

/**
 * A session with no log: the terminal's screen, as the apps mirror it, with
 * Herdr's hook offered where it would tie the session to its log. The hook
 * changes the agent's settings on the host: nothing is written before the
 * person has read what changes and said yes.
 */
function ScreenMirror({ c }: { c: ConversationController }) {
  const live = c.live;
  const [asking, setAsking] = useState(false);
  const [done, setDone] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [busy, run] = useBusy();
  return (
    <div className="screen-mirror">
      <div className="screen-head">
        <span className="label">{t("agent_screen_label")}</span>
        {live?.offerHook && !installed ? (
          <button type="button" className="btn btn-tinted btn-sm" disabled={busy} onClick={() => setAsking(true)}>
            <span className="btn-label">{t("agent_whole_conversation")}</span>
            {busy ? <Spinner size={14} className="btn-spinner" /> : null}
          </button>
        ) : null}
      </div>
      <pre className="screen-text">{live?.screen ?? ""}</pre>
      <Sheet
        open={asking}
        title={t("agent_link_ask_title", agentName(c.kind))}
        onDismiss={() => setAsking(false)}
        actions={[
          { label: t("agent_cancel"), act: () => setAsking(false) },
          {
            label: t("agent_install"),
            primary: true,
            act: () => {
              setAsking(false);
              run(async () => {
                await c.installHook();
                setInstalled(true);
                setDone(true);
              });
            },
          },
        ]}
      >
        <p className="sheet-message">{t(c.kind === "codex" ? "agent_link_ask_codex" : "agent_link_ask_claude", c.hostName)}</p>
      </Sheet>
      <Sheet open={done} label={t("agent_link_done")} onDismiss={() => setDone(false)} actions={[{ label: t("agent_ok"), primary: true, act: () => setDone(false) }]}>
        <p className="sheet-message">{t("agent_link_done")}</p>
      </Sheet>
    </div>
  );
}

/** What a switch needs answered: Claude Code's own question, a step of the agent's picker, or a word before files change. */
function SwitchDialogs({ dialog }: { dialog: SwitchDialog | null }) {
  if (!dialog) return null;
  switch (dialog.kind) {
    case "question":
      return (
        <Sheet
          open
          title={dialog.question.title}
          dismissible={false}
          actions={dialog.question.choices.map((choice, index) => ({ label: choice.label, primary: index === 0, act: () => dialog.answer(index) }))}
        >
          {dialog.question.message ? <p className="sheet-message pre">{dialog.question.message}</p> : null}
        </Sheet>
      );
    case "step":
      return (
        <Sheet open title={dialog.title} onDismiss={dialog.cancel} actions={[{ label: t("agent_cancel"), act: dialog.cancel }]} className="step-sheet">
          <div className="step-rows" role="listbox" aria-label={dialog.title}>
            {dialog.step.rows.map((row, index) => (
              <button key={index} type="button" className="step-row" role="option" aria-selected={row.marks.length > 0} onClick={() => dialog.pick(index)}>
                <span className="step-label" dir="auto">
                  {[row.label, ...row.marks].join(" ")}
                </span>
                {row.detail ? (
                  <span className="step-detail" dir="auto">
                    {row.detail}
                  </span>
                ) : null}
              </button>
            ))}
          </div>
        </Sheet>
      );
    case "saves":
      return (
        <Sheet
          open
          title={dialog.title}
          onDismiss={dialog.cancel}
          actions={[
            { label: t("agent_cancel"), act: dialog.cancel },
            { label: t("agent_switch_saves_continue"), primary: true, act: dialog.go },
          ]}
        >
          <p className="sheet-message">{dialog.message}</p>
        </Sheet>
      );
    case "bypass":
      return (
        <Sheet
          open
          title={t("agent_bypass_restart_title")}
          onDismiss={dialog.cancel}
          actions={[
            { label: t("agent_cancel"), act: dialog.cancel },
            { label: t("agent_restart"), primary: true, act: dialog.restart },
          ]}
        >
          <p className="sheet-message pre">{dialog.message}</p>
        </Sheet>
      );
    case "needsStart":
      return (
        <Sheet open label={dialog.message} onDismiss={dialog.close} actions={[{ label: t("agent_ok"), primary: true, act: dialog.close }]}>
          <p className="sheet-message">{dialog.message}</p>
        </Sheet>
      );
  }
}
