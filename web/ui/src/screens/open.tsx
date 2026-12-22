// Moving between what is open: dots under the title and a swipe of the
// message box on a phone, tabs over the page on a wide window, keys, and
// everything open at a glance.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { CSSProperties, MouseEvent, RefObject } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { api, path } from "../core/api";
import type { ListLive } from "../core/api";
import { t, tn } from "../core/l10n";
import { replaceWith } from "../core/nav";
import { alongOpen, closeOpen, lookedAt, markOpen, nextWaiting, openKey, openSessions, subscribeOpen } from "../core/open";
import type { OpenSession } from "../core/open";
import { stillNext } from "../app/motion";
import { agentHref, hasUnsaved } from "../app/router";
import type { Route } from "../app/router";
import { AgentMark, IconButton, useLayout } from "../ui/kit";
import { CloseIcon, ComposeIcon, GridIcon, PlusIcon } from "../ui/icons";
import { keptAt } from "./conversation/kept";
import { Row } from "./conversation/rows";

export const useOpen = (): OpenSession[] => useSyncExternalStore(subscribeOpen, openSessions);

const mac = /Mac|iPhone|iPad/.test(navigator.platform);
/** A browser keeps ⌘1 and Ctrl+Tab for its own tabs, so the row's keys are ⌃ on a Mac and Alt elsewhere. */
const keyName = (key: string): string => (mac ? `⌃${key}` : `Alt+${key}`);

export const currentOpen = (route: Route): string | null => (route.page === "conversation" ? openKey(route) : null);

const hrefOf = (one: OpenSession): string => `${agentHref(one.host, one.kind)}/${encodeURIComponent(one.session)}`;
const nameOf = (one: OpenSession): string => one.title ?? t("agent_web_conversation");

/** Shows one that is open: in the place of the one shown, so Back leaves them all at once. */
export function showOpen(one: OpenSession, route: Route): void {
  if (openKey(one) === currentOpen(route)) return;
  const href = hrefOf(one);
  if (route.page === "conversation" && !hasUnsaved()) {
    // It is there already, as another tab of a browser is: no page comes in.
    stillNext();
    replaceWith(href);
  } else {
    location.hash = href;
  }
}

/** Closes one; the agent goes on in its terminal. The one shown gives way to the one shown before it, the last one to its agent's list. */
export function closeOne(key: string, route: Route): void {
  const current = key === currentOpen(route);
  const next = closeOpen(key);
  if (!current || route.page !== "conversation") return;
  stillNext();
  replaceWith(next ? hrefOf(next) : agentHref(route.host, route.kind));
}

// ---- Dots ----

/** Under a phone's title: a dot for each thing open, the one shown wider, one that waits in orange, one at work in blue. */
export function OpenDots({ current }: { current: string }) {
  const open = useOpen();
  const layout = useLayout();
  if (layout.wide || open.length < 2) return null;
  const waiting = open.filter((one) => one.state === "waiting" && openKey(one) !== current).length;
  const label = [tn("agent_open_count", open.length), waiting > 0 ? tn("agent_open_waiting", waiting) : null, t("agent_open_show_all")].filter(Boolean).join(", ");
  return (
    <button type="button" className="open-dots" aria-label={label} title={t("agent_open_show_all")} onClick={() => layout.showAll()}>
      {open.map((one) => (
        <span key={openKey(one)} className={["open-dot", openKey(one) === current ? "is-current" : "", one.state ? `is-${one.state}` : ""].filter(Boolean).join(" ")} />
      ))}
    </button>
  );
}

// ---- Tabs ----

/** Over a wide window's page: a tab for each session open, one click apart. */
export function OpenTabs({ route }: { route: Route }) {
  const open = useOpen();
  const layout = useLayout();
  const strip = useRef<HTMLDivElement>(null);
  const current = currentOpen(route);
  const count = open.length;
  useLayoutEffect(() => {
    const box = strip.current;
    const tab = box?.querySelector<HTMLElement>(".open-tab.is-current");
    if (!box || !tab) return;
    // Only the strip moves to it, never the page.
    const start = tab.offsetLeft - 12;
    const end = tab.offsetLeft + tab.offsetWidth + 12;
    if (start < box.scrollLeft) box.scrollLeft = start;
    else if (end > box.scrollLeft + box.clientWidth) box.scrollLeft = end - box.clientWidth;
  }, [current, count]);
  const more = open.filter((one) => one.state === "waiting" && openKey(one) !== current).length;
  return (
    <div className="open-tabs">
      <div className="open-tabs-strip" ref={strip} role="tablist" aria-label={t("agent_open_title")}>
        {open.map((one, index) => {
          const key = openKey(one);
          const selected = key === current;
          return (
            <div key={key} className={selected ? "open-tab is-current" : "open-tab"}>
              <button
                type="button"
                role="tab"
                aria-selected={selected}
                className="open-tab-main"
                title={[nameOf(one), one.hostName, index < 9 ? keyName(String(index + 1)) : null].filter(Boolean).join(" · ")}
                onClick={() => showOpen(one, route)}
                onAuxClick={(event: MouseEvent) => {
                  if (event.button !== 1) return;
                  event.preventDefault();
                  closeOne(key, route);
                }}
              >
                <AgentMark kind={one.kind} size={16} />
                <span className="open-tab-title" dir="auto">
                  {nameOf(one)}
                </span>
                {one.state ? <span className={`open-dot is-${one.state}`} role="img" aria-label={t(one.state === "waiting" ? "agent_waiting" : "agent_working")} /> : null}
              </button>
              <button type="button" className="open-tab-close" aria-label={`${t("agent_close")}, ${nameOf(one)}`} title={selected ? `${t("agent_close")} · ${keyName("W")}` : t("agent_close")} onClick={() => closeOne(key, route)}>
                <CloseIcon size={13} />
              </button>
            </div>
          );
        })}
      </div>
      {route.page !== "hosts" ? (
        <a className="open-tabs-btn" href={`${agentHref(route.host, route.kind)}/new`} aria-label={t("agent_new_session")} title={t("agent_new_session")}>
          <PlusIcon size={16} />
        </a>
      ) : null}
      <button type="button" className="open-tabs-btn" aria-label={more > 0 ? `${t("agent_open_show_all")}, ${tn("agent_open_waiting", more)}` : t("agent_open_show_all")} title={`${t("agent_open_show_all")} · ${keyName("\\")}`} onClick={() => layout.showAll()}>
        <GridIcon size={16} />
      </button>
    </div>
  );
}

// ---- Keys ----

/** ⌃1–9 (Alt elsewhere) the tab, ⌃[ and ⌃] along the row, ⌃J the next one waiting, ⌃\ all of them, ⌃W closes; ⌃Tab where the browser leaves it to the page. */
export function useOpenKeys(route: Route, showAll: () => void): void {
  const now = useRef({ route, showAll });
  now.current = { route, showAll };
  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      if (event.isComposing || event.metaKey || document.querySelector(".sheet-overlay")) return;
      const { route, showAll } = now.current;
      const open = openSessions();
      const current = currentOpen(route);
      const tabKey = event.code === "Tab" && event.ctrlKey && !event.altKey;
      if (!tabKey && (event.shiftKey || (mac ? !event.ctrlKey || event.altKey : !event.altKey || event.ctrlKey))) return;
      let go: (() => void) | null = null;
      const show = (one: OpenSession | null | undefined): void => {
        if (one) go = () => showOpen(one, route);
      };
      const digit = /^Digit([1-9])$/.exec(event.code);
      if (tabKey) show(current ? alongOpen(current, event.shiftKey ? -1 : 1, true) : open[0]);
      else if (digit) show(open[Number(digit[1]) - 1]);
      else if (event.code === "BracketRight") show(current ? alongOpen(current, 1, true) : open[0]);
      else if (event.code === "BracketLeft") show(current ? alongOpen(current, -1, true) : open[open.length - 1]);
      else if (event.code === "KeyJ") show(nextWaiting(current));
      else if (event.code === "Backslash" && open.length > 0) go = showAll;
      else if (event.code === "KeyW" && current) go = () => closeOne(current, route);
      if (!go) return;
      event.preventDefault();
      event.stopPropagation();
      (go as () => void)();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

// ---- Who waits ----

const LOOK_MS = 5_000;

/** While more than one is open, looks at who waits or works among those not on screen; a session list that shows has looked already. */
export function useOpenLooks(route: Route): void {
  const several = useOpen().length > 1;
  const current = useRef(currentOpen(route));
  current.current = currentOpen(route);
  useEffect(() => {
    if (!several) return;
    let closed = false;
    let timer = 0;
    const look = async (): Promise<void> => {
      window.clearTimeout(timer);
      if (!document.hidden) {
        const agents = new Map(openSessions().filter((one) => openKey(one) !== current.current).map((one) => [`${one.host}/${one.kind}`, one]));
        await Promise.all(
          [...agents.values()].map(async ({ host, kind }) => {
            if (performance.now() - lookedAt(host, kind) < LOOK_MS - 500) return;
            try {
              const live = await api<ListLive>("GET", path("hosts", host, "agents", kind, "live"));
              if (!closed) markOpen(host, kind, live, current.current);
            } catch {
              // The next look tries again.
            }
          }),
        );
      }
      if (!closed) timer = window.setTimeout(() => void look(), LOOK_MS);
    };
    void look();
    const onVisible = (): void => {
      if (!document.hidden) void look();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      closed = true;
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [several]);
}

// ---- A picture of one ----

const nothing = (): void => {};
const none: string = "";

/** Its last rows as they were read, for a card and for the page a swipe brings in. */
function OpenPicture({ one }: { one: OpenSession }) {
  const c = keptAt(openKey(one));
  const from = Math.max(0, (c?.items.length ?? 0) - 12);
  return (
    <div className="open-picture conversation" aria-hidden="true" inert>
      <div className="conversation-column">
        {c ? (
          <div className="rows">
            {c.items.slice(from).map((item, index) => (
              <Row key={c.keys[from + index]} item={item} rowKey={c.keys[from + index]} opened={none} toggle={nothing} />
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

// ---- Everything open ----

export function OpenOverview({ route, open: shown, onClose }: { route: Route; open: boolean; onClose: () => void }) {
  const open = useOpen();
  const grid = useRef<HTMLDivElement>(null);
  const current = currentOpen(route);
  const waiting = open.filter((one) => one.state === "waiting").length;
  // Nothing left to show: it goes.
  useEffect(() => {
    if (shown && open.length === 0) onClose();
  }, [shown, open.length, onClose]);
  // The pictures are pages in small, as wide as a phone's.
  const sized = useCallback((element: HTMLDivElement | null) => {
    grid.current = element;
    if (!element) return;
    const fit = (): void => {
      const card = element.querySelector<HTMLElement>(".open-card-picture");
      if (card) element.style.setProperty("--picture-scale", String(card.clientWidth / 390));
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const hosts = useMemo(() => {
    const byHost = new Map<string, OpenSession[]>();
    for (const one of open) byHost.set(one.host, [...(byHost.get(one.host) ?? []), one]);
    return [...byHost.values()];
  }, [open]);
  const start = route.page === "hosts" ? open[0] : route;
  const newSession = start ? `${agentHref(start.host, start.kind)}/new` : null;
  return (
    <ModalOverlay className="open-overview" isOpen={shown} onOpenChange={(next) => (next ? undefined : onClose())}>
      <Modal className="open-overview-modal">
        <Dialog className="open-overview-dialog">
          <div className="open-overview-head">
            <div>
              <Heading slot="title" className="open-overview-title">
                {t("agent_open_title")}
              </Heading>
              {waiting > 0 ? <div className="open-overview-waiting">{tn("agent_open_waiting", waiting)}</div> : null}
            </div>
            <div className="open-overview-actions">
              {newSession ? (
                <a className="icon-btn icon-btn-glass" href={newSession} aria-label={t("agent_new_session")} title={t("agent_new_session")} onClick={onClose}>
                  <ComposeIcon />
                </a>
              ) : null}
              <button type="button" className="btn btn-tinted btn-md" onClick={onClose}>
                <span className="btn-label">{t("agent_done")}</span>
              </button>
            </div>
          </div>
          <div className="open-overview-body" ref={sized}>
            {hosts.map((sessions) => (
              <section key={sessions[0].host}>
                {hosts.length > 1 ? <h2 className="section-title">{sessions[0].hostName}</h2> : null}
                <div className="open-cards">
                  {sessions.map((one) => {
                    const key = openKey(one);
                    return (
                      <div key={key} className={key === current ? "open-card is-current" : "open-card"}>
                        <button
                          type="button"
                          className="open-card-main"
                          aria-current={key === current ? "page" : undefined}
                          onClick={() => {
                            onClose();
                            showOpen(one, route);
                          }}
                        >
                          <span className="open-card-picture">
                            <OpenPicture one={one} />
                          </span>
                          <span className="open-card-name">
                            <AgentMark kind={one.kind} size={16} />
                            <span className="open-card-title" dir="auto">
                              {nameOf(one)}
                            </span>
                          </span>
                          <span className={one.state ? `open-card-state is-${one.state}` : "open-card-state"}>{one.state ? t(one.state === "waiting" ? "agent_waiting" : "agent_working") : one.hostName}</span>
                        </button>
                        <IconButton label={`${t("agent_close")}, ${nameOf(one)}`} className="open-card-close" onClick={() => closeOne(key, route)}>
                          <CloseIcon size={14} />
                        </IconButton>
                      </div>
                    );
                  })}
                </div>
              </section>
            ))}
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

// ---- The swipe ----

/** What a swipe of the message box brings in, on its side of the page. */
export interface Peek {
  one: OpenSession;
  /** 1: the next, from the end edge. -1: the one before. */
  step: 1 | -1;
}

/** Between two fingers' moves this close to a side, the browser's own Back is meant. */
const EDGE = 24;

/** Whether something under the finger scrolls sideways itself, as a wide line of code does. */
function scrollsSideways(from: Element | null, until: Element): boolean {
  for (let box = from; box && box !== until; box = box.parentElement) {
    if (box.scrollWidth > box.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(box).overflowX)) return true;
  }
  return false;
}

/**
 * A sideways drag that starts on the message box moves along the row: the
 * page follows the finger with the next one beside it, and settles past a
 * third of the way or on a flick. While the box has the keyboard, a drag
 * there is for its words.
 */
export function useOpenSwipe(composer: RefObject<HTMLElement | null>, route: Extract<Route, { page: "conversation" }>, key: string, on: boolean): [Peek | null, RefObject<HTMLDivElement | null>] {
  const [peek, setPeek] = useState<Peek | null>(null);
  const beside = useRef<HTMLDivElement>(null);
  const offset = useRef(0);
  const place = useCallback(
    (x: number, transition = "") => {
      offset.current = x;
      const screen = composer.current?.closest(".screen");
      if (!screen) return;
      const parts = [...screen.querySelectorAll<HTMLElement>(":scope > .screen-body, :scope > .bar-layer, :scope > .composer, :scope > .jumps")];
      for (const part of parts) {
        part.style.transition = transition;
        part.style.transform = x === 0 && !transition ? "" : `translateX(${x}px)`;
      }
      const page = beside.current;
      if (page) {
        page.style.transition = transition;
        page.style.transform = `translateX(calc(${x}px + ${page.dataset.from}))`;
      }
    },
    [composer],
  );
  // The page beside is drawn a moment after the drag begins: it takes its place then.
  useLayoutEffect(() => {
    if (peek) place(offset.current);
  }, [peek, place]);

  useEffect(() => {
    const box = composer.current;
    if (!on || !box) return;
    const dir = document.documentElement.dir === "rtl" ? -1 : 1;
    let from: { x: number; y: number } | null = null;
    let moving = false;
    let found: Peek | null = null;
    let last: { x: number; at: number }[] = [];
    const back = (): void => {
      from = null;
      if (!moving) return;
      moving = false;
      document.documentElement.classList.remove("open-sliding");
      place(0, "transform 260ms var(--move-ease)");
      window.setTimeout(() => {
        if (moving) return;
        place(0);
        setPeek(null);
      }, 270);
    };
    const start = (event: TouchEvent): void => {
      if (moving || event.touches.length !== 1) return back();
      const touch = event.touches[0];
      const target = event.target as Element;
      const typing = box.contains(document.activeElement) && /TEXTAREA|INPUT/.test(document.activeElement?.tagName ?? "");
      if (typing || touch.clientX < EDGE || touch.clientX > window.innerWidth - EDGE || scrollsSideways(target, box)) return;
      from = { x: touch.clientX, y: touch.clientY };
      found = null;
      last = [];
    };
    const move = (event: TouchEvent): void => {
      if (!from) return;
      const touch = event.touches[0];
      const x = touch.clientX - from.x;
      const y = touch.clientY - from.y;
      if (!moving) {
        if (Math.abs(x) < 8 && Math.abs(y) < 8) return;
        if (Math.abs(x) < Math.abs(y) * 1.2 || openSessions().length < 2) {
          from = null;
          return;
        }
        moving = true;
        document.documentElement.classList.add("open-sliding");
      }
      event.preventDefault();
      const step = x * dir < 0 ? 1 : -1;
      const one = alongOpen(key, step);
      if (found?.step !== step || found?.one !== one) {
        found = one ? { one, step } : null;
        setPeek(found);
      }
      last = [...last.filter((sample) => event.timeStamp - sample.at < 150), { x: touch.clientX, at: event.timeStamp }];
      // Nothing beyond the ends: the page gives a little and no more.
      place(one ? x : Math.sign(x) * Math.min(56, Math.abs(x) * 0.25));
    };
    const end = (event: TouchEvent): void => {
      if (!moving || !from) return back();
      const x = event.changedTouches[0].clientX - from.x;
      const first = last[0];
      const speed = first ? (event.changedTouches[0].clientX - first.x) / Math.max(1, event.timeStamp - first.at) : 0;
      const width = window.innerWidth;
      const far = Math.abs(x) > width / 3 || (Math.abs(speed) > 0.3 && Math.sign(speed) === Math.sign(x));
      const going = found;
      if (!going || !far) return back();
      from = null;
      navigator.vibrate?.(8);
      learnSwipe();
      place(-going.step * dir * width, "transform 240ms var(--move-ease)");
      window.setTimeout(() => {
        moving = false;
        document.documentElement.classList.remove("open-sliding");
        showOpen(going.one, route);
      }, 240);
    };
    box.addEventListener("touchstart", start, { passive: true });
    box.addEventListener("touchmove", move, { passive: false });
    box.addEventListener("touchend", end);
    box.addEventListener("touchcancel", back);
    return () => {
      document.documentElement.classList.remove("open-sliding");
      box.removeEventListener("touchstart", start);
      box.removeEventListener("touchmove", move);
      box.removeEventListener("touchend", end);
      box.removeEventListener("touchcancel", back);
    };
  }, [composer, key, on, place, route]);
  return [peek, beside];
}

/** The page a swipe brings in: what was read of it, under its title, over a box as this one's. */
export function OpenPeek({ peek, ref }: { peek: Peek; ref: RefObject<HTMLDivElement | null> }) {
  const dir = document.documentElement.dir === "rtl" ? -1 : 1;
  const from = `${peek.step * dir * 100}%`;
  return (
    <div className="open-peek" ref={ref} data-from={from} style={{ transform: `translateX(${from})` } as CSSProperties} aria-hidden="true">
      <OpenPicture one={peek.one} />
      <div className="open-peek-bar">
        <div className="bar-titles">
          <div className="bar-title" dir="auto">
            {nameOf(peek.one)}
          </div>
          <div className="bar-subtitle">{peek.one.hostName}</div>
        </div>
      </div>
      <div className="open-peek-foot">
        <div className="box" />
      </div>
    </div>
  );
}

// ---- The tip ----

const tipKey = "muxview.openTip";

function tipDue(): boolean {
  try {
    return localStorage.getItem(tipKey) === null;
  } catch {
    return false;
  }
}

let tipShown = false;
const tipListeners = new Set<() => void>();

function setTip(on: boolean): void {
  if (tipShown === on) return;
  tipShown = on;
  tipListeners.forEach((listener) => listener());
}

function learnSwipe(): void {
  try {
    localStorage.setItem(tipKey, "seen");
  } catch {
    // Not kept: the tip may come once more.
  }
  setTip(false);
}

/** Once, as a second session opens on a phone: how to move between them. */
export function OpenTip() {
  const open = useOpen();
  const layout = useLayout();
  const touch = useMemo(() => window.matchMedia("(pointer: coarse)").matches, []);
  const several = !layout.wide && touch && open.length > 1;
  useEffect(() => {
    if (!several || !tipDue()) return;
    learnSwipe();
    setTip(true);
    return () => setTip(false);
  }, [several]);
  const on = useSyncExternalStore(
    (listener) => {
      tipListeners.add(listener);
      return () => tipListeners.delete(listener);
    },
    () => tipShown,
  );
  if (!on) return null;
  return (
    <div className="open-tip" role="status">
      <span>{t("agent_open_swipe_tip", open.length)}</span>
      <button type="button" className="icon-btn icon-btn-plain" aria-label={t("agent_close")} onClick={() => setTip(false)}>
        <CloseIcon size={14} />
      </button>
    </div>
  );
}
