// An agent's home, as the apps' tabs: its sessions, its projects and Setup.
// On a phone it is a page of its own; on a wide window it fills the sidebar.

import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, MouseEvent, ReactNode, RefObject } from "react";
import { api, path } from "../core/api";
import type { Host, ListLive, OtherAgent, Session } from "../core/api";
import { isSearchable, ranges } from "../core/fold";
import { ltr, t, tn } from "../core/l10n";
import { replaceAddress, replaceWith } from "../core/nav";
import { markOpen, openKey } from "../core/open";
import { agentName } from "../core/options";
import { clock, dayTitle, relativeTime } from "../core/time";
import { keep, keptValue, useResource } from "../app/resource";
import { agentHref, hasUnsaved, isHome, parseRoute, sameAgent } from "../app/router";
import type { Route } from "../app/router";
import { AgentMark, BackButton, Bar, Empty, IconLink, InlineLoading, Loading, LiveWord, Problem, Screen, SectionTitle, Spinner, useLayout } from "../ui/kit";
import { BackIcon, ComposeIcon, SearchIcon, CloseIcon } from "../ui/icons";
import { SetupTab } from "./setup";

export type Tab = "sessions" | "projects" | "setup";

/** What the header shows of an agent: its name, its host's name, and whether a session can start. */
export interface AgentInfo {
  name: string;
  host: string;
  canStart: boolean;
}

const infoKey = (host: string, kind: string): string => `info:${host}/${kind}`;

/** The header's words, from whichever tab read them last. */
export function useAgentInfo(host: string, kind: string): [AgentInfo, (info: Partial<AgentInfo>) => void] {
  const hostName = keptValue<Host[]>("hosts")?.find((known) => known.id === host)?.name ?? host;
  const fallback: AgentInfo = { name: agentName(kind), host: hostName, canStart: false };
  const [info, setInfo] = useState<AgentInfo>(() => keptValue<AgentInfo>(infoKey(host, kind)) ?? fallback);
  useEffect(() => {
    setInfo(keptValue<AgentInfo>(infoKey(host, kind)) ?? fallback);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [host, kind]);
  const update = useCallback(
    (next: Partial<AgentInfo>) => {
      setInfo((current) => {
        const merged = { ...current, ...next };
        keep(infoKey(host, kind), merged);
        return merged;
      });
    },
    [host, kind],
  );
  return [info, update];
}

/** The tab the sidebar showed last for each agent, while the page shows one of its sessions. */
const lastTabs = new Map<string, Tab>();

export function tabOf(route: Route): Tab | null {
  if (route.page === "sessions") return "sessions";
  if (route.page === "projects" || route.page === "project") return "projects";
  if (route.page === "setup") return "setup";
  return null;
}

const tabOrder: Tab[] = ["sessions", "projects", "setup"];

export function Tabs({ host, kind, current }: { host: string; kind: string; current: Tab }) {
  const base = agentHref(host, kind);
  const tab = (name: Tab, label: string, href: string) => (
    <a className={name === current ? "segment current" : "segment"} href={href} aria-current={name === current ? "page" : undefined}>
      {label}
    </a>
  );
  // The tab shown wears one pill, which slides to the tab tapped.
  return (
    <nav className="segmented sliding" aria-label={agentName(kind)} style={{ "--segment-at": Math.max(0, tabOrder.indexOf(current)), "--segments": tabOrder.length } as CSSProperties}>
      {tab("sessions", t("agent_sessions"), base)}
      {tab("projects", t("agent_projects"), `${base}/projects`)}
      {tab("setup", t("agent_setup"), `${base}/setup`)}
    </nav>
  );
}

/** A tab's page, fading in as its tab is picked. The tab the home opens with is there at once, as the page around it is: coming back from a session, its list would otherwise go away and fade in again. */
function TabBody(props: { route: Route & { host: string; kind: string }; tab: Tab; onInfo: (info: Partial<AgentInfo>) => void; embedded: boolean }) {
  const [opened] = useState(props.tab);
  const [picked, setPicked] = useState(false);
  if (!picked && props.tab !== opened) setPicked(true);
  return (
    <div className={picked ? "tab-body picked" : "tab-body"} key={props.tab}>
      <TabPage {...props} />
    </div>
  );
}

function TabPage({ route, tab, onInfo, embedded }: { route: Route & { host: string; kind: string }; tab: Tab; onInfo: (info: Partial<AgentInfo>) => void; embedded: boolean }) {
  if (tab === "projects") return <ProjectsTab host={route.host} kind={route.kind} currentKey={route.page === "project" ? route.key : null} onInfo={onInfo} />;
  if (tab === "setup") return <SetupTab host={route.host} kind={route.kind} route={route} onInfo={onInfo} />;
  return (
    <SessionsTab
      host={route.host}
      kind={route.kind}
      initialQuery={route.page === "sessions" ? route.q : ""}
      ownsAddress={route.page === "sessions"}
      current={route.page === "conversation" ? route.session : null}
      onInfo={onInfo}
      embedded={embedded}
    />
  );
}

/** An agent's home as a page of its own: a phone, or a wide window without its sidebar. */
export function AgentHomeScreen({ route }: { route: Extract<Route, { page: "sessions" | "projects" | "setup" }> }) {
  const [info, setInfo] = useAgentInfo(route.host, route.kind);
  const tab = tabOf(route) ?? "sessions";
  useEffect(() => {
    document.title = `${tab === "projects" ? `${t("agent_projects")} · ` : ""}${info.name} · Muxview`;
  }, [info.name, tab]);
  return (
    <Screen
      className="agent-screen"
      bar={
        <Bar
          start={<BackButton href="#/" />}
          title={info.name}
          subtitle={info.host}
          end={
            info.canStart ? (
              <IconLink label={t("agent_new_session")} href={`${agentHref(route.host, route.kind)}/new`}>
                <ComposeIcon />
              </IconLink>
            ) : null
          }
        />
      }
    >
      <div className="page-column">
        {/* Part of the page: they go up with it, under the bar. */}
        <div className="page-tabs">
          <Tabs host={route.host} kind={route.kind} current={tab} />
        </div>
        <TabBody route={route} tab={tab} onInfo={setInfo} embedded={false} />
      </div>
    </Screen>
  );
}

/** The sidebar's floating top, measured, so a search field sticks under it however tall it is. */
export function useSideTop(): [RefObject<HTMLDivElement | null>, RefObject<HTMLDivElement | null>] {
  const pane = useRef<HTMLDivElement>(null);
  const top = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const measure = (): void => {
      pane.current?.style.setProperty("--side-top", `${top.current?.offsetHeight ?? 0}px`);
    };
    measure();
    const observer = new ResizeObserver(measure);
    if (top.current) observer.observe(top.current);
    return () => observer.disconnect();
  }, []);
  return [pane, top];
}

/** An agent's home in the wide window's sidebar, beside whatever the page shows. */
export function AgentSidebar({ route }: { route: Exclude<Route, { page: "hosts" }> }) {
  const [info, setInfo] = useAgentInfo(route.host, route.kind);
  const key = `${route.host}/${route.kind}`;
  const tab = tabOf(route) ?? lastTabs.get(key) ?? "sessions";
  useEffect(() => {
    lastTabs.set(key, tab);
  }, [key, tab]);
  const [pane, top] = useSideTop();
  /**
   * A pick in the sidebar changes what the page beside it shows. Another of
   * the same kind (a session while one shows, a project, a Setup page) takes
   * its place: Back then leaves it, rather than going back through every one
   * picked. A page with changes not saved asks first, as for any link.
   */
  const pick = (event: MouseEvent<HTMLElement>): void => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const link = (event.target as Element).closest<HTMLAnchorElement>('a[href^="#/"]');
    const href = link?.getAttribute("href");
    if (!link || !href || link.target || hasUnsaved()) return;
    const next = parseRoute(href);
    if (isHome(route) || isHome(next) || next.page !== route.page || !sameAgent(next, route)) return;
    event.preventDefault();
    replaceWith(href);
  };
  return (
    <div className="side-pane" ref={pane} onClick={pick}>
      <div className="side-top" ref={top}>
        <div className="side-head">
          <a className="icon-btn icon-btn-plain" href="#/" aria-label={t("agent_back")} title={t("agent_back")}>
            <BackIcon />
          </a>
          <div className="side-agent">
            <AgentMark kind={route.kind} size={28} />
            <div className="side-agent-text">
              <div className="side-agent-name">{info.name}</div>
              <div className="side-agent-host">{info.host}</div>
            </div>
          </div>
          {info.canStart ? (
            <IconLink label={t("agent_new_session")} href={`${agentHref(route.host, route.kind)}/new`}>
              <ComposeIcon />
            </IconLink>
          ) : (
            <span className="icon-btn-space" />
          )}
        </div>
        <div className="side-tabs">
          <Tabs host={route.host} kind={route.kind} current={tab} />
        </div>
      </div>
      <div className="side-body">
        <TabBody route={route} tab={tab} onInfo={setInfo} embedded />
      </div>
    </div>
  );
}

// ---- Session rows ----

/**
 * Asks for the titles of rows not read yet once they scroll into view, a
 * batch at a time, as the apps do; [filled] gets the sessions as they come.
 */
function useDetails(host: string, kind: string, filled: (sessions: Session[]) => void): (element: HTMLElement | null) => void {
  const wanted = useRef(new Set<string>());
  const timer = useRef<number | undefined>(undefined);
  const observer = useRef<IntersectionObserver | null>(null);
  const callback = useRef(filled);
  callback.current = filled;

  useEffect(() => {
    let closed = false;
    const fetchDetails = async (): Promise<void> => {
      timer.current = undefined;
      const ids = [...wanted.current].slice(0, 40);
      ids.forEach((id) => wanted.current.delete(id));
      try {
        const { sessions } = await api<{ sessions: Session[] }>("POST", path("hosts", host, "agents", kind, "sessions", "details"), { ids });
        if (!closed) callback.current(sessions);
      } catch {
        // The rows keep their quiet mark until the list is drawn again.
      }
      if (wanted.current.size > 0 && !closed) timer.current = window.setTimeout(() => void fetchDetails(), 150);
    };
    observer.current = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        const id = (entry.target as HTMLElement).dataset.id;
        if (id) wanted.current.add(id);
        observer.current?.unobserve(entry.target);
      }
      if (wanted.current.size > 0 && timer.current === undefined) timer.current = window.setTimeout(() => void fetchDetails(), 150);
    });
    return () => {
      closed = true;
      observer.current?.disconnect();
      observer.current = null;
      window.clearTimeout(timer.current);
      timer.current = undefined;
      wanted.current.clear();
    };
  }, [host, kind]);

  return useCallback((element: HTMLElement | null) => {
    if (element) observer.current?.observe(element);
  }, []);
}

/** "…the words…" with the match in bold, as the apps show it under a result. */
function Snippet({ snippet, query }: { snippet: string; query: string }) {
  const words = `…${snippet}…`;
  const parts: ReactNode[] = [];
  let at = 0;
  for (const [start, end] of ranges(query, words)) {
    if (start > at) parts.push(words.slice(at, start));
    parts.push(<b key={start}>{words.slice(start, end)}</b>);
    at = end;
  }
  if (at < words.length) parts.push(words.slice(at));
  return (
    <div className="session-snippet" dir="auto">
      {parts}
    </div>
  );
}

export function SessionRow({
  session,
  home,
  found,
  timeOfDay = false,
  withProject = true,
  current = false,
  watch,
  onPick,
  busy = false,
}: {
  session: Session;
  home: string;
  found?: { query: string; snippet?: string };
  timeOfDay?: boolean;
  withProject?: boolean;
  current?: boolean;
  watch?: (element: HTMLElement | null) => void;
  /** A tap picks it from a list, rather than opening its page. */
  onPick?: () => void;
  /** Picked, and on its way: a spinner in place of its time. */
  busy?: boolean;
}) {
  const href = `${home}/${encodeURIComponent(session.id)}` + (found ? `?find=${encodeURIComponent(found.query)}` : "");
  const when = timeOfDay ? clock(session.mtime * 1000) : relativeTime(session.mtime);
  return (
    <a
      className="session-row"
      href={href}
      data-id={session.id}
      ref={session.details ? undefined : watch}
      aria-current={current ? "page" : undefined}
      aria-busy={busy || undefined}
      onClick={
        onPick &&
        ((event) => {
          // One opened in a tab of its own goes there, as any link.
          if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
          event.preventDefault();
          onPick();
        })
      }
    >
      <div className="session-top">
        {/* As in the apps: a title not read yet is a quiet mark, and a session without one is Untitled. */}
        {session.title ? (
          <span className="session-title" dir="auto">
            {session.title}
          </span>
        ) : (
          <span className={session.details ? "session-title untitled" : "session-title pending"}>{session.details ? t("agent_untitled") : "…"}</span>
        )}
        {busy ? <Spinner size={14} /> : <span className="session-time">{when}</span>}
      </div>
      {session.live || (withProject && session.project) ? (
        <div className="session-sub">
          <LiveWord live={session.live} background={session.background} />
          {withProject && session.project ? (
            <span className="session-project" dir="auto">
              {session.project}
            </span>
          ) : null}
        </div>
      ) : null}
      {found?.snippet ? <Snippet snippet={found.snippet} query={found.query} /> : null}
    </a>
  );
}

function OtherRow({ agent, home, current }: { agent: OtherAgent; home: string; current: boolean }) {
  return (
    <a className="session-row" href={`${home}/${encodeURIComponent(agent.id)}`} aria-current={current ? "page" : undefined}>
      <div className="session-top">
        <span className={agent.title ? "session-title" : "session-title untitled"} dir="auto">
          {agent.title ?? t("agent_untitled")}
        </span>
      </div>
      <div className="session-sub">
        <LiveWord live={agent.live} background={agent.background} />
        {agent.folder ? <span className="session-project mono-path">{ltr(agent.folder)}</span> : null}
      </div>
    </a>
  );
}

// ---- Sessions ----

/** A page of the session list, as in the apps. */
export const SESSIONS_PAGE = 50;
/** Between looks at who is working or waiting while a session list shows, as in the apps. */
const LIST_LOOK_MS = 3_000;

interface SessionsAnswer extends Omit<ListLive, "sessions"> {
  home: { name: string; path: string };
  host?: string;
  canStart: boolean;
  sessions: Session[];
}

interface SearchState {
  query: string;
  /** Sessions whose logs matched, with the words around the match. */
  hits: Map<string, string>;
  searched: number;
  total: number;
  state: "idle" | "running" | "done" | "failed";
  error: string;
}

/**
 * The last search of an agent's sessions that finished: coming back from a
 * session it found lands on the same results, as in the apps.
 */
let lastSearch: { key: string; query: string; hits: Map<string, string>; searched: number; total: number } | null = null;

const idleSearch: SearchState = { query: "", hits: new Map(), searched: 0, total: 0, state: "idle", error: "" };

function SessionsTab({
  host,
  kind,
  initialQuery,
  ownsAddress,
  current,
  onInfo,
  embedded,
}: {
  host: string;
  kind: string;
  initialQuery: string;
  ownsAddress: boolean;
  current: string | null;
  onInfo: (info: Partial<AgentInfo>) => void;
  embedded: boolean;
}) {
  const home = agentHref(host, kind);
  const listKey = `sessions:${host}/${kind}`;
  const [answer, setAnswer] = useState<SessionsAnswer | null>(() => keptValue<SessionsAnswer>(listKey) ?? null);
  const [error, setError] = useState<unknown>(null);
  const [round, setRound] = useState(0);
  const [shown, setShown] = useState(SESSIONS_PAGE);
  const [field, setField] = useState(initialQuery);
  const [search, setSearch] = useState<SearchState>(idleSearch);
  const owns = useRef(ownsAddress);
  owns.current = ownsAddress;
  const latest = useRef(answer);
  latest.current = answer;
  const info = useRef(onInfo);
  info.current = onInfo;
  const currentKey = useRef<string | null>(null);
  currentKey.current = current ? openKey({ host, kind, session: current }) : null;

  /** Kept for the next visit, so Back shows the list at once and where it was. */
  const update = useCallback(
    (change: (current: SessionsAnswer) => SessionsAnswer) => {
      setAnswer((current) => {
        if (!current) return current;
        const next = change(current);
        keep(listKey, next);
        return next;
      });
    },
    [listKey],
  );

  useEffect(() => {
    let live = true;
    api<SessionsAnswer>("GET", path("hosts", host, "agents", kind, "sessions")).then(
      (found) => {
        if (!live) return;
        keep(listKey, found);
        setAnswer(found);
        setError(null);
        info.current({ name: found.home.name, canStart: found.canStart, ...(found.host ? { host: found.host } : {}) });
      },
      (failure: unknown) => {
        if (live) setError(failure);
      },
    );
    return () => {
      live = false;
    };
  }, [host, kind, listKey, round]);

  // Who is working or waiting, looked at again every 3 seconds while the list shows, as in the apps.
  const listed = answer !== null;
  useEffect(() => {
    if (!listed) return;
    let timer: number | undefined;
    let closed = false;
    const look = async (): Promise<void> => {
      timer = undefined;
      if (closed) return;
      if (!document.hidden) {
        try {
          const next = await api<ListLive>("GET", path("hosts", host, "agents", kind, "live"));
          if (closed) return;
          markOpen(host, kind, next, currentKey.current);
          update((now) => ({
            ...now,
            herdr: next.herdr,
            others: next.others ?? [],
            sessions: now.sessions.map((session) => {
              const state = next.sessions?.[session.id.toLowerCase()];
              const live = state?.live ?? null;
              const background = state?.background ?? null;
              return session.live === live && (session.background ?? null) === background ? session : { ...session, live, background };
            }),
          }));
        } catch {
          // The next look tries again.
        }
      }
      if (!closed) timer = window.setTimeout(() => void look(), LIST_LOOK_MS);
    };
    timer = window.setTimeout(() => void look(), LIST_LOOK_MS);
    // A tab in the background doesn't look; back in front, it looks at once.
    const onVisible = (): void => {
      if (document.hidden || timer === undefined) return;
      window.clearTimeout(timer);
      void look();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      closed = true;
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [listed, host, kind, update]);

  const watch = useDetails(host, kind, (filled) => {
    update((now) => {
      const byId = new Map(filled.map((session) => [session.id, session]));
      // Who runs it is the last look's word.
      return { ...now, sessions: now.sessions.map((session) => (byId.has(session.id) ? { ...byId.get(session.id)!, live: session.live, background: session.background } : session)) };
    });
  });

  // ---- Search ----

  // Titles match at once; the logs are searched on the server once the typing
  // pauses, newest first, a batch at a time, and each batch's matches show as
  // they come.
  const controller = useRef<AbortController | null>(null);
  const searchTimer = useRef<number | undefined>(undefined);
  const searchKey = `${host}/${kind}`;

  const runSearch = useCallback(
    async (query: string) => {
      const abort = new AbortController();
      controller.current = abort;
      const still = (): boolean => !abort.signal.aborted;
      try {
        const response = await fetch(`${path("hosts", host, "agents", kind, "search")}?q=${encodeURIComponent(query)}`, {
          credentials: "same-origin",
          headers: { "X-Muxview": "1" },
          signal: abort.signal,
        });
        if (!response.ok || !response.body) {
          const data = await response.json().catch(() => null);
          throw new Error(data?.error ?? t("agent_web_server_answered", response.status));
        }
        const reader = response.body.getReader();
        const decoder = new TextDecoder();
        let buffer = "";
        let finished = false;
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          for (let newline = buffer.indexOf("\n"); newline >= 0; newline = buffer.indexOf("\n")) {
            const line = buffer.slice(0, newline).trim();
            buffer = buffer.slice(newline + 1);
            if (!line || !still()) continue;
            const part = JSON.parse(line) as { hits?: { id: string; snippet: string }[]; searched?: number; total?: number; done?: boolean; error?: string };
            if (part.error) {
              finished = true;
              setSearch((now) => ({ ...now, state: "failed", error: part.error! }));
            } else if (part.done) {
              finished = true;
              setSearch((now) => {
                lastSearch = { key: searchKey, query, hits: new Map(now.hits), searched: now.searched, total: now.total };
                return { ...now, state: "done" };
              });
            } else {
              setSearch((now) => {
                const hits = new Map(now.hits);
                for (const hit of part.hits ?? []) if (!hits.has(hit.id)) hits.set(hit.id, hit.snippet);
                return { ...now, hits, searched: part.searched ?? now.searched, total: part.total ?? now.total };
              });
            }
          }
        }
        if (!finished && still()) throw new Error(t("agent_web_connection_closed"));
      } catch (failure) {
        if (!still()) return;
        setSearch((now) => ({ ...now, state: "failed", error: failure instanceof Error ? failure.message : String(failure) }));
      } finally {
        if (controller.current === abort) controller.current = null;
      }
    },
    [host, kind, searchKey],
  );

  const searchFor = useCallback(
    (words: string) => {
      const query = words.trim();
      // The address keeps the words: coming back from a session lands on the same results.
      if (owns.current) replaceAddress(query ? `${home}?q=${encodeURIComponent(query)}` : home);
      controller.current?.abort();
      controller.current = null;
      window.clearTimeout(searchTimer.current);
      if (!isSearchable(query)) {
        setSearch({ ...idleSearch, query });
        return;
      }
      setSearch({ query, hits: new Map(), searched: 0, total: latest.current?.sessions.length ?? 0, state: "running", error: "" });
      searchTimer.current = window.setTimeout(() => void runSearch(query), 400);
    },
    [home, runSearch],
  );

  // The words the page was opened with: back from a session a search found, the same results without searching again.
  const started = useRef(false);
  useEffect(() => {
    if (started.current || !listed || !initialQuery.trim()) return;
    started.current = true;
    const kept = lastSearch;
    if (kept && kept.key === searchKey && kept.query === initialQuery.trim()) {
      setSearch({ query: kept.query, hits: new Map(kept.hits), searched: kept.searched, total: kept.total, state: "done", error: "" });
    } else {
      searchFor(initialQuery);
    }
  }, [listed, initialQuery, searchKey, searchFor]);

  useEffect(
    () => () => {
      controller.current?.abort();
      window.clearTimeout(searchTimer.current);
    },
    [],
  );

  // ---- Paging ----

  const more = useRef<HTMLDivElement | null>(null);
  const sessions = answer?.sessions ?? [];
  const running = useMemo(() => sessions.filter((session) => session.live), [sessions]);
  const older = useMemo(() => sessions.filter((session) => !session.live), [sessions]);
  const hasMore = older.length > shown;
  useEffect(() => {
    const element = more.current;
    if (!element || !hasMore) return;
    // The next page comes as the end of the rows shown so far scrolls in.
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          observer.disconnect();
          setShown((value) => value + SESSIONS_PAGE);
        }
      },
      { rootMargin: "400px 0px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, [hasMore, shown]);

  if (!answer) {
    if (error) return <Problem error={error} retry={() => setRound((value) => value + 1)} />;
    return embedded ? <InlineLoading label={t("agent_web_reading_sessions")} /> : <Loading label={t("agent_web_reading_sessions")} />;
  }

  const searching = isSearchable(search.query) && isSearchable(field.trim());
  const others = answer.others ?? [];
  const showField = sessions.length > 0 || Boolean(initialQuery) || field !== "";

  let body: ReactNode;
  if (searching) {
    const titleMatches = (session: Session): boolean => Boolean(session.title) && ranges(search.query, session.title!).length > 0;
    const found = sessions.filter((session) => search.hits.has(session.id) || titleMatches(session));
    body = (
      <div className="results">
        {found.length > 0 ? (
          <div className="list-rows">
            {found.map((session) => (
              <SessionRow key={session.id} session={session} home={home} watch={watch} current={session.id === current} found={{ query: search.query, snippet: search.hits.get(session.id) }} />
            ))}
          </div>
        ) : null}
        {search.state === "running" ? (
          <InlineLoading label={t("agent_search_progress", search.searched, search.total)} />
        ) : search.state === "failed" ? (
          <div className="inline-problem">{t("agent_search_failed", search.error)}</div>
        ) : found.length === 0 ? (
          <Empty>{t("agent_search_none")}</Empty>
        ) : null}
      </div>
    );
  } else {
    const rest = older.slice(0, shown);
    const days: { title: string; sessions: Session[] }[] = [];
    for (const session of rest) {
      const title = dayTitle(session.mtime);
      if (days.length === 0 || days[days.length - 1].title !== title) days.push({ title, sessions: [] });
      days[days.length - 1].sessions.push(session);
    }
    body = (
      <>
        {answer.herdr === "missing" ? (
          <div className="banner">
            <div className="banner-title">{t("agent_mux_tip_missing_title", t("agent_mux_herdr"))}</div>
            <p className="banner-body">{t("agent_keep_body", answer.host ?? host)}</p>
          </div>
        ) : null}
        {running.length + others.length > 0 ? (
          <>
            <SectionTitle>{t("agent_now")}</SectionTitle>
            <div className="list-rows">
              {running.map((session) => (
                <SessionRow key={session.id} session={session} home={home} watch={watch} timeOfDay current={session.id === current} />
              ))}
              {others.map((agent) => (
                <OtherRow key={agent.id} agent={agent} home={home} current={agent.id === current} />
              ))}
            </div>
          </>
        ) : null}
        {sessions.length === 0 && others.length === 0 ? <Empty>{t("agent_no_sessions")}</Empty> : null}
        {days.map((day) => (
          <Fragment key={day.title}>
            <SectionTitle>{day.title}</SectionTitle>
            <div className="list-rows">
              {day.sessions.map((session) => (
                <SessionRow key={session.id} session={session} home={home} watch={watch} timeOfDay current={session.id === current} />
              ))}
            </div>
          </Fragment>
        ))}
        {hasMore ? (
          <div ref={more}>
            <InlineLoading label={t("agent_sessions_loading_more")} />
          </div>
        ) : null}
      </>
    );
  }

  return (
    <div className="sessions">
      {showField ? (
        <SearchField
          value={field}
          sticky={embedded}
          onChange={(value) => {
            setField(value);
            searchFor(value);
          }}
        />
      ) : null}
      {body}
    </div>
  );
}

export function SearchField({ value, onChange, sticky, autoFocus }: { value: string; onChange: (value: string) => void; sticky: boolean; autoFocus?: boolean }) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <div className={sticky ? "search sticky" : "search"}>
      <span className="search-icon" aria-hidden="true">
        <SearchIcon />
      </span>
      <input
        ref={input}
        type="search"
        className="search-input"
        placeholder={t("agent_search_sessions")}
        aria-label={t("agent_search_sessions")}
        autoComplete="off"
        autoCapitalize="off"
        spellCheck={false}
        enterKeyHint="search"
        dir="auto"
        autoFocus={autoFocus}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape" && value) {
            event.preventDefault();
            onChange("");
          }
        }}
      />
      {value ? (
        <button
          type="button"
          className="search-clear"
          aria-label={t("agent_close")}
          onClick={() => {
            onChange("");
            input.current?.focus();
          }}
        >
          <CloseIcon size={14} />
        </button>
      ) : null}
    </div>
  );
}

// ---- Projects ----

interface Project {
  key: string;
  name: string;
  cwd: string | null;
  count: number;
  mtime: number;
}
interface Projects {
  home: { name: string };
  canStart: boolean;
  homeFolder: string;
  projects: Project[];
}
interface OneProject {
  home: { name: string };
  canStart: boolean;
  homeFolder: string;
  project: Project;
  sessions: Session[];
}

/** A path under the home folder as "~/…", to show. */
export function shownPath(full: string, homeFolder: string): string {
  if (full === homeFolder) return ltr("~");
  return ltr(full.startsWith(homeFolder + "/") ? "~" + full.slice(homeFolder.length) : full);
}

function ProjectsTab({ host, kind, currentKey, onInfo }: { host: string; kind: string; currentKey: string | null; onInfo: (info: Partial<AgentInfo>) => void }) {
  const home = agentHref(host, kind);
  const found = useResource(`projects:${host}/${kind}`, () => api<Projects>("GET", path("hosts", host, "agents", kind, "projects")));
  const data = found.data;
  useEffect(() => {
    if (data) onInfo({ name: data.home.name, canStart: data.canStart });
  }, [data, onInfo]);
  if (!data) return found.loading ? <Loading label={t("agent_web_reading_sessions")} /> : <Problem error={found.error} retry={found.reload} />;
  if (data.projects.length === 0) return <Empty>{t("agent_no_sessions")}</Empty>;
  return (
    <div className="list-rows projects">
      {data.projects.map((project) => (
        <a key={project.key} className="session-row project-row" href={`${home}/projects/${encodeURIComponent(project.key)}`} aria-current={project.key === currentKey ? "page" : undefined}>
          <div className="session-top">
            <span className="session-title" dir="auto">
              {project.name}
            </span>
            <span className="count-badge" aria-label={tn("agent_session_count", project.count)}>
              {project.count}
            </span>
          </div>
          <div className="session-sub">
            {project.cwd ? <span className="session-project mono-path">{shownPath(project.cwd, data.homeFolder)}</span> : null}
            <span className="session-time-inline">{relativeTime(project.mtime)}</span>
          </div>
        </a>
      ))}
    </div>
  );
}

/** One project: New session in its folder, then its sessions. */
export function ProjectScreen({ route }: { route: Extract<Route, { page: "project" }> }) {
  const home = agentHref(route.host, route.kind);
  const layout = useLayout();
  const found = useResource(`project:${route.host}/${route.kind}/${route.key}`, () =>
    api<OneProject>("GET", `${path("hosts", route.host, "agents", route.kind, "project")}?key=${encodeURIComponent(route.key)}`),
  );
  const [sessions, setSessions] = useState<Session[] | null>(null);
  const data = found.data;
  useEffect(() => {
    if (data) setSessions(data.sessions);
  }, [data]);
  useEffect(() => {
    if (data) document.title = `${data.project.name} · ${data.home.name} · Muxview`;
  }, [data]);
  const watch = useDetails(route.host, route.kind, (filled) => {
    const byId = new Map(filled.map((session) => [session.id, session]));
    setSessions((now) => now?.map((session) => byId.get(session.id) ?? session) ?? now);
  });
  const project = data?.project;
  return (
    <Screen
      bar={
        <Bar
          start={<BackButton href={`${home}/projects`} />}
          title={project?.name ?? t("agent_projects")}
          subtitle={project?.cwd && data ? shownPath(project.cwd, data.homeFolder) : undefined}
        />
      }
    >
      <div className={layout.sidebar ? "page-column wide-pane" : "page-column"}>
        {!data ? (
          found.loading ? (
            <Loading label={t("agent_web_reading_sessions")} />
          ) : (
            <Problem error={found.error} retry={found.reload} />
          )
        ) : (
          <>
            {data.canStart && project?.cwd ? (
              <div className="group">
                <div className="group-rows">
                  <a className="row row-link" href={`${home}/new?project=${encodeURIComponent(project.cwd)}`}>
                    <span className="row-leading accent">
                      <ComposeIcon size={20} />
                    </span>
                    <span className="row-text">
                      <span className="row-title accent-text">{t("agent_new_session")}</span>
                    </span>
                  </a>
                </div>
              </div>
            ) : null}
            <SectionTitle>{tn("agent_session_count", sessions?.length ?? 0)}</SectionTitle>
            <div className="list-rows">
              {(sessions ?? []).map((session) => (
                <SessionRow key={session.id} session={session} home={home} watch={watch} withProject={false} />
              ))}
            </div>
          </>
        )}
      </div>
    </Screen>
  );
}
