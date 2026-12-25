// The foot of a conversation, floating over it: what the agent asks, the
// completion list, and the message box (or Find's bar in its place).

import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore } from "react";
import type { RefObject } from "react";
import type { DialogChoice, DialogLayout, Live, Working } from "../../core/api";
import { createCompleter } from "../../core/completer";
import { onDraftsChanged } from "../../core/drafts";
import { t } from "../../core/l10n";
import { agentName, savedOptions, speakerName, startSummary } from "../../core/options";
import { relativeTime } from "../../core/time";
import { spinners, workingText } from "../../core/working";
import { Button, Spinner, useBusy } from "../../ui/kit";
import { Sheet } from "../../ui/overlays";
import { ArrowUpIcon, ChevronDownIcon, ChevronUpIcon, CloseIcon, SearchIcon, StopIcon } from "../../ui/icons";
import { DropOverlay, useAttachments } from "../attach";
import { OpenTip } from "../open";
import type { ConversationController } from "./controller";
import { MarkedLines } from "./marked";

/**
 * Composer buttons leave the focus in the box: on a phone the keyboard
 * stays up, so nothing moves under the finger and the tap lands (Safari
 * lost Send's click when the keyboard closed first). A touch's pointerdown
 * holds back the mousedown that would move the focus; the click still comes.
 */
export const keepFocus = {
  onPointerDown: (event: { preventDefault(): void }) => event.preventDefault(),
  onMouseDown: (event: { preventDefault(): void }) => event.preventDefault(),
};

export function Composer({ c, composerRef }: { c: ConversationController; composerRef: RefObject<HTMLDivElement | null> }) {
  const field = useRef<HTMLTextAreaElement>(null);
  const [initial] = useState(() => c.initialDraft());
  const [text, setText] = useState(initial);
  /** The draft the box last matched: one from another browser replaces it only while the box still shows it. */
  const stored = useRef(initial);
  const enterSends = useMemo(() => window.matchMedia("(hover: hover) and (pointer: fine)").matches, []);
  const typing = c.typing();
  const boxShown = typing && !c.findShowing;
  const shown = useRef(boxShown);
  shown.current = boxShown;

  const grow = useCallback(() => {
    const box = field.current;
    if (!box) return;
    box.style.height = "auto";
    box.style.height = `${Math.min(box.scrollHeight, Math.round(window.innerHeight * 0.4))}px`;
  }, []);

  /** The box changed, by typing or from here: it fits its text, which is kept as the session's draft. */
  const edited = useCallback(() => {
    const box = field.current;
    if (!box) return;
    grow();
    c.saveDraft(box.value);
    stored.current = box.value;
    setText(box.value);
  }, [c, grow]);

  useEffect(() => {
    const stop = onDraftsChanged(() => {
      const box = field.current;
      const next = c.initialDraft();
      if (!box || next === stored.current || box.value !== stored.current) return;
      box.value = next;
      stored.current = next;
      setText(next);
      grow();
    });
    c.refreshDrafts();
    return stop;
  }, [c, grow]);

  // Commands, files and Claude Code's suggestion; its keys go first.
  const completer = useMemo(
    () =>
      createCompleter({
        field: () => field.current,
        boxShown: () => shown.current,
        base: c.base,
        kind: c.kind,
        send: () => c.sendNow(),
        edited: () => edited(),
        keyboard: enterSends,
        looking: t("agent_completion_looking"),
      }),
    [c, edited, enterSends],
  );
  const completion = useSyncExternalStore(completer.subscribe, completer.state);

  useLayoutEffect(() => {
    c.field = field.current;
    c.onEdited = edited;
    c.completer = completer;
    return () => {
      c.completer = null;
      completer.dispose();
    };
  }, [c, completer, edited]);

  // The box went (Find took its place, or the agent stopped), or came back: the list goes with it.
  useEffect(() => {
    completer.boxChanged();
    // A draft of several lines gets its height once the box shows.
    if (boxShown) grow();
  }, [boxShown, completer, grow]);

  const files = useAttachments({
    hostId: c.hostId,
    kind: c.kind,
    field,
    ready: () => shown.current,
    inserted: () => {
      edited();
      completer.refresh();
    },
  });
  useEffect(() => {
    c.uploading = files.uploading;
  }, [c, files.uploading]);

  const stopping = c.stops(text);
  const sendDisabled = c.sendBlocked() || files.uploading || (!stopping && !text.trim());
  const live = c.live;
  const canContinue = c.canResume() && !c.resumes();
  const list = completion.list;
  const listId = `completion${useId().replace(/:/g, "")}`;

  return (
    <div className="composer" ref={composerRef}>
      <div className="composer-inner">
        <OpenTip />
        <LivePanel c={c} live={live} />
        {list && boxShown ? <CompletionList id={listId} list={list} keyboard={enterSends} onPick={(index) => completer.pick(index, false)} onSuggestion={() => completer.takeSuggestion()} /> : null}
        {c.findShowing ? <FindBar c={c} /> : null}
        <div className="box" hidden={!boxShown}>
          {files.button}
          <textarea
            ref={field}
            className="box-field"
            rows={1}
            dir="auto"
            defaultValue={initial}
            placeholder={t("agent_message", speakerName(c.kind))}
            aria-label={t("agent_message", speakerName(c.kind))}
            role="combobox"
            aria-autocomplete="list"
            aria-controls={listId}
            aria-expanded={Boolean(list && list.kind === "items")}
            aria-activedescendant={list?.kind === "items" && list.active >= 0 ? `${listId}-${list.active}` : undefined}
            enterKeyHint={enterSends ? "send" : "enter"}
            onInput={() => {
              edited();
              completer.refresh();
            }}
            onKeyDown={(event) => {
              if (completer.key(event.nativeEvent)) {
                event.preventDefault();
                event.stopPropagation();
                return;
              }
              // Enter sends where there is a keyboard to hold Shift on; on a phone it starts a new line, and the Send button sends.
              if (enterSends && event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
                event.preventDefault();
                c.sendNow();
              }
            }}
            onKeyUp={(event) => {
              if (["ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"].includes(event.key)) completer.refresh();
            }}
            onClick={() => completer.refresh()}
            onFocus={() => completer.refresh()}
            onBlur={() => completer.blur()}
            onPaste={files.onPaste}
          />
          <button
            type="button"
            className={stopping ? "send-btn stop" : "send-btn"}
            aria-label={stopping ? t("agent_stop") : t("agent_send")}
            title={stopping ? t("agent_stop") : t("agent_send")}
            disabled={sendDisabled}
            aria-busy={c.stopping || c.resuming || undefined}
            {...keepFocus}
            onClick={() => c.sendOrStop()}
          >
            {c.stopping || c.resuming ? <Spinner size={16} className="on-accent" /> : stopping ? <StopIcon /> : <ArrowUpIcon />}
          </button>
        </div>
        {canContinue && !c.findShowing ? <ContinueButton c={c} /> : null}
      </div>
      <DropOverlay shown={files.dragging} />
    </div>
  );
}

/** Continue: Herdr opens the session again. A log written this recently may still be open in another terminal: it asks first. */
export function ContinueButton({ c }: { c: ConversationController }) {
  const [busy, run] = useBusy();
  const [asking, setAsking] = useState(false);
  const go = (): void => run(() => c.continueSession());
  const mtime = c.head?.mtime;
  return (
    <>
      <Button
        variant="primary"
        size="lg"
        className="continue-btn"
        busy={busy}
        onClick={() => {
          if (mtime && Date.now() / 1000 - mtime < 30 * 60) setAsking(true);
          else go();
        }}
      >
        {t("agent_continue")}
      </Button>
      <Sheet
        open={asking}
        title={t("agent_continue_recent_title")}
        onDismiss={() => setAsking(false)}
        actions={[
          { label: t("agent_cancel"), act: () => setAsking(false) },
          {
            label: t("agent_continue"),
            primary: true,
            act: () => {
              setAsking(false);
              go();
            },
          },
        ]}
      >
        <p className="sheet-message">{t("agent_continue_recent_body", mtime ? relativeTime(mtime, true) : "", agentName(c.kind))}</p>
      </Sheet>
    </>
  );
}

/** What the agent asks, Herdr's word when it can't be asked, and where Continue reopens the session. */
export function LivePanel({ c, live }: { c: ConversationController; live: Live | null }) {
  // The question before a switch made here shows in a dialog of its own.
  const switching = useSyncExternalStore(c.switcher.subscribe, c.switcher.state).dialog?.kind === "question";
  if (!live) return null;
  const dialog = switching ? null : live.dialog;
  const running = c.running();
  const notes: string[] = [];
  if (live.herdr === "unreachable" && live.error) notes.push(live.error);
  if (live.herdr === "missing") notes.push(t("agent_web_herdr_missing_note"));
  if (live.herdr === "off") notes.push(t("agent_web_herdr_off_note"));
  // A session that resumes when a message goes to it has no Continue to explain, as in the apps.
  const continueNotes: string[] = [];
  if ((live.herdr === "running" || live.herdr === "stopped") && !running && !live.resumes && !c.findShowing) {
    continueNotes.push(t("agent_continue_note", c.hostName));
    const summary = startSummary(savedOptions(c.hostId, c.kind), c.kind);
    if (summary) continueNotes.push(summary);
  }
  if (!dialog && notes.length === 0 && continueNotes.length === 0) return null;
  return (
    <div className="live-panel">
      {dialog ? <DialogCard c={c} dialog={dialog} /> : null}
      {notes.length > 0 || continueNotes.length > 0 ? (
        <div className="live-notes">
          {notes.map((note, index) => (
            <div key={`n${index}`} className="live-note" dir="auto">
              {note}
            </div>
          ))}
          {continueNotes.map((note, index) => (
            <div key={`c${index}`} className="live-note">
              {note}
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

/**
 * A dialog the agent waits at, with the keys that answer it. Claude Code's
 * own dialog is drawn natively when it sorts into a layout, its rows picking
 * the choices, as in the apps; any other dialog shows as its terminal does.
 */
function DialogCard({ c, dialog }: { c: ConversationController; dialog: NonNullable<Live["dialog"]> }) {
  // A side question's panel comes with its answer, and its footer says what its keys do.
  const side = dialog.answer !== undefined;
  const layout = side ? null : (dialog.layout ?? null);
  // The native card's rows pick the choices; Esc and Enter stay.
  const keys = layout ? dialog.keys.filter((key) => !/^\d+$/.test(key.key)) : dialog.keys;
  return (
    <div className={layout ? "ask is-native" : "ask"}>
      {layout ? (
        <NativeDialog c={c} layout={layout} text={dialog.text} />
      ) : (
        <pre className="ask-text" dir="auto">
          {dialog.text}
        </pre>
      )}
      {side ? null : (
        <div className="ask-note" dir="auto">
          {t(layout ? "agent_dialog_note_native" : "agent_dialog_note", speakerName(c.kind))}
        </div>
      )}
      {keys.length > 0 ? (
        <div className="ask-keys">
          {keys.map((key, index) => (
            <KeyButton key={`${index}:${key.key}`} c={c} label={key.label} keyName={key.key} answer={dialog.answer} />
          ))}
        </div>
      ) : null}
    </div>
  );
}

/**
 * Claude Code's dialog in the page's own pieces: its title, the code or diff
 * it asks about, its question, and a row for each choice, grouped as the
 * terminal groups them. A new dialog opens where its question starts, so a
 * long diff doesn't push the choices out of sight.
 */
function NativeDialog({ c, layout, text }: { c: ConversationController; layout: DialogLayout; text: string }) {
  const scroller = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLDivElement>(null);
  const questionAt = layout.parts.findIndex((part) => part.type === "question");
  useLayoutEffect(() => {
    const box = scroller.current;
    const target = anchor.current;
    if (!box || !target) return;
    box.scrollTop = Math.max(0, target.offsetTop - 10);
  }, [text]);
  const groups: DialogChoice[][] = [];
  for (const choice of layout.choices) {
    if (groups.length === 0 || choice.setApart) groups.push([choice]);
    else groups[groups.length - 1].push(choice);
  }
  return (
    <div className="dialog" ref={scroller}>
      {layout.parts.map((part, index) => {
        const at = index === questionAt ? anchor : undefined;
        switch (part.type) {
          case "tabs":
            return (
              <div key={index} className="dialog-tabs" dir="auto">
                {part.text}
              </div>
            );
          case "title":
            return (
              <div key={index} className="dialog-title-block">
                <div className="dialog-title" dir="auto">
                  {part.text}
                </div>
                {part.note ? (
                  <div className="dialog-title-note" dir="auto">
                    {part.note}
                  </div>
                ) : null}
              </div>
            );
          case "text":
            return (
              <div key={index} className="dialog-text" dir="auto">
                {part.text}
              </div>
            );
          case "code":
            return (
              <div key={index} className="dialog-code" dir="ltr">
                {part.lines.map((line, row) => (
                  <div key={row} className={`dialog-code-line is-${line.change}`}>
                    {line.text || "\u00a0"}
                  </div>
                ))}
              </div>
            );
          case "question":
            return (
              <div key={index} ref={at} className="dialog-question" dir="auto">
                {part.text}
              </div>
            );
        }
      })}
      <div className="dialog-choices" ref={questionAt < 0 ? anchor : undefined}>
        {groups.map((group, index) => (
          <div key={index} className="dialog-group">
            {group.map((choice) => (
              <ChoiceRow key={choice.position} c={c} choice={choice} />
            ))}
          </div>
        ))}
      </div>
      {layout.footer ? (
        <div className="dialog-footer" dir="auto">
          {layout.footer}
        </div>
      ) : null}
    </div>
  );
}

/** One choice: its digit in a disc (or its box), its words, and the key the terminal names for it. The row Enter would pick is tinted. */
function ChoiceRow({ c, choice }: { c: ConversationController; choice: DialogChoice }) {
  const [busy, run] = useBusy();
  const words = [choice.label, choice.note, choice.detail].filter(Boolean).join(", ");
  const box = choice.checked !== null;
  return (
    <button
      type="button"
      className={`dialog-choice${choice.marked ? " is-marked" : ""}`}
      aria-busy={busy || undefined}
      aria-label={words}
      disabled={c.answering}
      {...(box ? { role: "checkbox", "aria-checked": choice.checked ?? false } : {})}
      {...keepFocus}
      onClick={() => run(() => c.pickChoice(choice.position))}
    >
      {box ? (
        <span className={choice.checked ? "dialog-box is-checked" : "dialog-box"} aria-hidden="true">
          {choice.checked ? "✓" : null}
        </span>
      ) : (
        <span className="dialog-badge" aria-hidden="true">
          {choice.key ?? "›"}
        </span>
      )}
      <span className="dialog-choice-words" aria-hidden="true">
        <span className="dialog-choice-label" dir="auto">
          {choice.label}
        </span>
        {[choice.note, choice.detail].filter(Boolean).map((under, index) => (
          <span key={index} className="dialog-choice-under" dir="auto">
            {under}
          </span>
        ))}
      </span>
      {busy ? <Spinner size={16} /> : choice.hint ? <span className="dialog-hint" aria-hidden="true">{choice.hint}</span> : null}
    </button>
  );
}

function KeyButton({ c, label, keyName, answer }: { c: ConversationController; label: string; keyName: string; answer?: string }) {
  const [busy, run] = useBusy();
  const [copied, setCopied] = useState(false);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return (
    <button
      type="button"
      className={busy ? "ask-key is-busy" : "ask-key"}
      aria-busy={busy || undefined}
      disabled={c.answering && keyName !== "copy"}
      {...keepFocus}
      onClick={() => {
        // Claude Code's `c` copies to the clipboard of the computer it runs on; from here it goes to this one's, with ✓ on the key for a moment, as the apps do.
        if (keyName === "copy") {
          void c.copyAnswer(answer ?? "").then((done) => {
            if (!done) return;
            setCopied(true);
            window.clearTimeout(timer.current);
            timer.current = window.setTimeout(() => setCopied(false), 1500);
          });
        } else {
          run(() => c.pressKey(keyName));
        }
      }}
    >
      <span className="ask-key-label" dir="auto">
        {copied ? "✓" : label}
      </span>
      {busy ? <Spinner size={14} /> : null}
    </button>
  );
}

function CompletionList({
  id,
  list,
  keyboard,
  onPick,
  onSuggestion,
}: {
  id: string;
  list: NonNullable<ReturnType<ReturnType<typeof createCompleter>["state"]>["list"]>;
  keyboard: boolean;
  onPick: (index: number) => void;
  onSuggestion: () => void;
}) {
  const active = useRef<HTMLDivElement>(null);
  useEffect(() => {
    active.current?.scrollIntoView({ block: "nearest" });
  });
  return (
    // A tap or click on a row keeps the focus in the box.
    <div className="completion" role="listbox" id={id} aria-label={t("agent_completion_list")} {...keepFocus}>
      {list.kind === "note" ? (
        <div className="completion-row note" role="option" aria-disabled="true" aria-selected="false">
          {list.text}
        </div>
      ) : list.kind === "suggestion" ? (
        <div className="completion-row suggestion" role="option" aria-selected="false" title={t("agent_completion_use_suggestion")} onClick={onSuggestion}>
          <span className="completion-label" dir="auto">
            {list.text}
          </span>
          {keyboard ? <span className="keycap">Tab</span> : null}
        </div>
      ) : (
        list.items.map((item, index) => (
          <div
            key={`${item.kind}:${item.insert}:${index}`}
            id={`${id}-${index}`}
            ref={index === list.active ? active : undefined}
            className={index === list.active ? "completion-row active" : "completion-row"}
            role="option"
            aria-selected={index === list.active}
            onClick={() => onPick(index)}
          >
            <span className={item.kind === "command" ? "completion-label" : "completion-label mono"} dir="auto">
              {item.label}
            </span>
            {item.hint ? <span className="completion-hint">{item.hint}</span> : null}
            {item.tag ? <span className="completion-tag">{item.tag}</span> : null}
            {item.detail ? (
              <span className="completion-detail" dir="auto">
                {item.detail}
              </span>
            ) : null}
          </div>
        ))
      )}
    </div>
  );
}

/** Find's bar, in the message box's place: the words, how many, older and newer, and Close. */
function FindBar({ c }: { c: ConversationController }) {
  const finder = c.finder;
  const state = useSyncExternalStore(finder.subscribe, finder.state);
  const input = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    c.findField = input.current;
    return () => {
      if (c.findField === input.current) c.findField = null;
    };
  }, [c]);
  return (
    <div className="find">
      {state.note ? <div className="find-note">{state.note}</div> : null}
      <div className="find-bar">
        <div className="find-field">
          <span className="search-icon" aria-hidden="true">
            <SearchIcon />
          </span>
          <input
            ref={input}
            type="search"
            className="find-input"
            dir="auto"
            placeholder={t("agent_find_placeholder")}
            aria-label={t("agent_find_placeholder")}
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            enterKeyHint="search"
            value={state.text}
            onChange={(event) => finder.setText(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                finder.submit(event.shiftKey);
              } else if (event.key === "Escape") {
                event.preventDefault();
                finder.end();
              }
            }}
          />
          {state.count ? (
            <span className="find-count" aria-live="polite">
              {state.count}
            </span>
          ) : null}
        </div>
        <button type="button" className="icon-btn icon-btn-plain" aria-label={t("agent_find_previous")} title={t("agent_find_previous")} disabled={!state.canPrevious} {...keepFocus} onClick={() => finder.previous()}>
          <ChevronUpIcon size={20} />
        </button>
        <button type="button" className="icon-btn icon-btn-plain" aria-label={t("agent_find_next")} title={t("agent_find_next")} disabled={!state.canNext} {...keepFocus} onClick={() => finder.next()}>
          <ChevronDownIcon size={20} />
        </button>
        <button type="button" className="icon-btn icon-btn-plain" aria-label={t("agent_close")} title={t("agent_close")} onClick={() => finder.end()}>
          <CloseIcon />
        </button>
      </div>
    </div>
  );
}

/** The agent at work: its own spinner, its words, a time that counts on, and the steps and notes over and under the line. */
export function WorkingRow({ kind, working, at }: { kind: string; working: Working | null; at: number }) {
  const spinner = spinners[kind] ?? spinners.claude;
  const [frame, setFrame] = useState(spinner.frames.length - 1);
  const [, tick] = useReducer((value: number) => value + 1, 0);
  useEffect(() => {
    const still = window.matchMedia("(prefers-reduced-motion: reduce)");
    const timer = window.setInterval(() => {
      if (!still.matches) setFrame((value) => (value + 1) % spinner.frames.length);
      tick();
    }, spinner.ms);
    return () => window.clearInterval(timer);
  }, [spinner]);
  const later = Math.floor((performance.now() - at) / 1000);
  // Without a line read off the screen, the apps' own word.
  const line = working ? workingText(working, later) : t("agent_working");
  return (
    <div className="row working-row" role="status" dir="auto">
      {(working?.steps ?? []).map((step, index) => (
        <div key={index} className="working-step">
          <div className="step-title">{step.title}</div>
          <MarkedLines lines={step.under} className="step-under" />
        </div>
      ))}
      <div className="working-head">
        <span className={`spin spin-${kind}`} aria-hidden="true">
          {spinner.frames[frame]}
        </span>
        <span className="working-line">{line}</span>
      </div>
      <MarkedLines lines={working ? [...working.progress, ...working.notes] : []} className="working-note" />
    </div>
  );
}
