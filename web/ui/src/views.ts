// The page's screens: sign-in, the hosts and their agents, an agent's
// sessions, and one conversation followed live.

import { api, ApiError, path } from "./api";
import type { Background, Head, HostAgents, Host, Item, ListLive, Live, OtherAgent, OutboxEntry, Session, TranscriptEvent, Working } from "./api";
import { attachCompletion } from "./completion";
import { attachFiles } from "./attach";
import { busy, clear, clock, copyText, h, modal, relativeTime, toast } from "./dom";
import { draft, moveDraft, setDraft } from "./drafts";
import { takeFirst } from "./handoff";
import { cameFrom, listBack, replaceAddress, replaceWith } from "./nav";
import { dateLocale, ltr, t, tn } from "./l10n";
import { agentName, savedOptions, speakerName, startSummary } from "./options";
import { statusLines as titleStatus } from "./status";
import { switcher } from "./switch";
import { finder } from "./find";
import { isSearchable, ranges } from "./fold";
import { isLongOutput, renderItem } from "./render";
import type { Openings } from "./render";

export interface View {
  el: HTMLElement;
  close(): void;
  /** True while the page holds changes not saved yet: leaving asks first. */
  unsaved?(): boolean;
}

export function topBar(title: string, back: string | null, subtitle?: HTMLElement | string | null, trailing?: HTMLElement | null): HTMLElement {
  const backLink = back
    ? h(
        "a",
        {
          class: "back",
          href: back,
          "aria-label": t("agent_back"),
          // Back to the page it came from is the browser's Back, so the history doesn't grow a copy of it.
          onclick: (event: MouseEvent) => {
            if (event.metaKey || event.ctrlKey || event.shiftKey || !cameFrom(back)) return;
            event.preventDefault();
            history.back();
          },
        },
        "‹",
      )
    : h("span", { class: "back-space" });
  return h(
    "header",
    { class: "bar" },
    backLink,
    h("div", { class: "titles" }, h("div", { class: "title" }, title), subtitle ? h("div", { class: "subtitle" }, subtitle) : null),
    trailing ?? h("span", { class: "back-space" }),
  );
}

/** An agent's home: its sessions, its projects and Setup, as the apps' tabs. */
export function homeTabs(hostId: string, kind: string, current: "sessions" | "projects" | "setup"): HTMLElement {
  const base = `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`;
  const tab = (name: "sessions" | "projects" | "setup", label: string, href: string): HTMLElement =>
    h("a", { class: "tab" + (name === current ? " current" : ""), href, "aria-current": name === current ? "page" : null }, label);
  return h(
    "nav",
    { class: "tabs" },
    tab("sessions", t("agent_sessions"), base),
    tab("projects", t("agent_projects"), `${base}/projects`),
    tab("setup", t("agent_setup"), `${base}/setup`),
  );
}

export interface SessionRows {
  /**
   * A session's row; one a search found opens with Find on its words, and
   * shows the words around the match. Under a day's heading, [timeOfDay]
   * gives only the time.
   */
  row(session: Session, found?: { query: string; snippet?: string }, timeOfDay?: boolean): HTMLElement;
  /** A running agent whose log the list doesn't hold. */
  other(agent: OtherAgent): HTMLElement;
  /** A row that left the page asks for nothing more. */
  forget(row: HTMLElement): void;
  close(): void;
}

/**
 * Session rows as the lists show them: the title, then the project's name
 * (not on a project's own page, [withProject] false) and the time. A row
 * whose title is not read yet asks for it once it scrolls into view, a
 * batch at a time, and [filled] gets the sessions as they come.
 */
export function sessionRows(hostId: string, kind: string, filled: (sessions: Session[]) => void, withProject = true): SessionRows {
  const home = `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`;
  const wanted = new Set<string>();
  let timer: number | undefined;
  let closed = false;

  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const id = (entry.target as HTMLElement).dataset.id;
      if (id) wanted.add(id);
      observer.unobserve(entry.target);
    }
    if (wanted.size > 0 && timer === undefined) timer = window.setTimeout(fetchDetails, 150);
  });

  async function fetchDetails(): Promise<void> {
    timer = undefined;
    const ids = [...wanted].slice(0, 40);
    ids.forEach((id) => wanted.delete(id));
    try {
      const { sessions } = await api<{ sessions: Session[] }>("POST", path("hosts", hostId, "agents", kind, "sessions", "details"), { ids });
      if (!closed) filled(sessions);
    } catch {
      // The rows keep their quiet mark until the list is drawn again.
    }
    if (wanted.size > 0 && !closed) timer = window.setTimeout(fetchDetails, 150);
  }

  function row(session: Session, found?: { query: string; snippet?: string }, timeOfDay = false): HTMLElement {
    const href = `${home}/${encodeURIComponent(session.id)}` + (found ? `?find=${encodeURIComponent(found.query)}` : "");
    const when = timeOfDay ? clock(session.mtime * 1000) : relativeTime(session.mtime);
    const item = h(
      "a",
      { class: "item", href, "data-id": session.id },
      h(
        "div",
        { class: "item-main" },
        // As in the apps: a title not read yet is a quiet mark, and a session without one is Untitled.
        session.title
          ? h("div", { class: "item-title" }, session.title)
          : h("div", { class: "item-title " + (session.details ? "untitled" : "pending") }, session.details ? t("agent_untitled") : "…"),
        h("div", { class: "item-sub" }, liveWord(session.live, session.background), [withProject ? session.project : null, when].filter(Boolean).join(" · ")),
        found?.snippet ? snippetLine(found.snippet, found.query) : null,
      ),
    );
    if (!session.details) observer.observe(item);
    return item;
  }

  function other(agent: OtherAgent): HTMLElement {
    return h(
      "a",
      { class: "item", href: `${home}/${encodeURIComponent(agent.id)}`, "data-agent": agent.id },
      h(
        "div",
        { class: "item-main" },
        h("div", { class: "item-title" + (agent.title ? "" : " untitled") }, agent.title ?? t("agent_untitled")),
        h("div", { class: "item-sub" }, liveWord(agent.live, agent.background), agent.folder ? ltr(agent.folder) : ""),
      ),
    );
  }

  return {
    row,
    other,
    forget: (item) => observer.unobserve(item),
    close() {
      closed = true;
      observer.disconnect();
      if (timer !== undefined) clearTimeout(timer);
    },
  };
}

/** "…the words…" with the match in bold, as the apps show it under a result. */
function snippetLine(snippet: string, query: string): HTMLElement {
  const words = `…${snippet}…`;
  const line = h("div", { class: "item-snippet" });
  let at = 0;
  for (const [start, end] of ranges(query, words)) {
    if (start > at) line.append(words.slice(at, start));
    line.append(h("b", null, words.slice(start, end)));
    at = end;
  }
  if (at < words.length) line.append(words.slice(at));
  return line;
}

export function spinnerRow(text: string): HTMLElement {
  return h("div", { class: "loading" }, h("span", { class: "spinner", "aria-hidden": "true" }), text);
}

export function problem(error: unknown): HTMLElement {
  return h("div", { class: "problem" }, error instanceof Error ? error.message : String(error));
}

// ---- Sign-in ----

export function signInView(done: () => void): View {
  const input = h("input", { type: "password", autocomplete: "current-password", placeholder: t("agent_web_token"), "aria-label": t("agent_web_token") });
  const button = h("button", { class: "primary", type: "submit" }, t("agent_web_sign_in"));
  const form = h(
    "form",
    {
      class: "signin",
      onsubmit: (event: Event) => {
        event.preventDefault();
        void busy(button, async () => {
          await api("POST", "/api/login", { token: input.value });
          done();
        });
      },
    },
    h("h1", null, "Muxview"),
    h("p", null, t("agent_web_token_hint")),
    input,
    button,
  );
  setTimeout(() => input.focus(), 0);
  return { el: h("main", { class: "page narrow" }, form), close() {} };
}

// ---- Hosts ----

const herdrWords: Record<string, string> = {
  running: "agent_web_herdr_running",
  stopped: "agent_web_herdr_stopped",
  missing: "agent_web_herdr_missing",
  unreachable: "agent_web_herdr_unknown",
  off: "agent_web_history_only",
};

export function hostsView(): View {
  const list = h("div", { class: "list" }, spinnerRow(t("agent_web_loading_hosts")));
  const el = h("div", null, topBar("Muxview", null), h("main", { class: "page" }, list));
  void (async () => {
    try {
      const { hosts } = await api<{ hosts: Host[] }>("GET", "/api/hosts");
      clear(list);
      if (hosts.length === 0) list.appendChild(h("div", { class: "empty" }, t("agent_web_no_hosts")));
      for (const host of hosts) list.appendChild(hostCard(host));
    } catch (error) {
      clear(list);
      list.appendChild(problem(error));
    }
  })();
  return { el, close() {} };
}

function hostCard(host: Host): HTMLElement {
  const body = h("div", { class: "card-body" }, spinnerRow(t("agent_web_agents_looking", host.name)));
  const status = h("span", { class: "card-status" });
  const card = h("section", { class: "card" }, h("h2", null, host.name, status), body);
  void (async () => {
    try {
      const found = await api<HostAgents>("GET", path("hosts", host.id, "agents"));
      status.textContent = herdrWords[found.herdr] ? t(herdrWords[found.herdr]) : found.herdr;
      clear(body);
      if (found.homes.length === 0) body.appendChild(h("div", { class: "empty" }, t("agent_web_no_agent_folders")));
      for (const home of found.homes) {
        const running = found.agents.filter((agent) => agent.kind === home.kind).length;
        body.appendChild(
          h(
            "a",
            { class: "item", href: `#/h/${encodeURIComponent(host.id)}/${encodeURIComponent(home.kind)}` },
            h("div", { class: "item-main" }, h("div", { class: "item-title" }, home.name), h("div", { class: "item-sub" }, ltr(home.path))),
            h("div", { class: "item-side" }, running > 0 ? h("span", { class: "badge live" }, tn("agent_web_running_count", running)) : null, home.installed ? null : h("span", { class: "badge" }, t("agent_web_not_on_path"))),
          ),
        );
      }
    } catch (error) {
      clear(body);
      body.appendChild(problem(error));
    }
  })();
  return card;
}

// ---- Sessions ----

/** The words for an agent's state, as the apps word it on the lists and the session screen. */
function statusWord(status: string | null | undefined): string {
  switch (status) {
    case "working":
      return t("agent_working");
    case "blocked":
      return t("agent_waiting");
    case "done":
      return t("agent_finished");
    default:
      return t("agent_ready");
  }
}

/** A list row's state: "Finished · 2 in the background" for an agent that ended its turn with work still running. */
function liveWord(live: string | null, background?: number | null): HTMLElement | null {
  if (!live) return null;
  const label = statusWord(live);
  const atRest = live === "idle" || live === "done";
  return h("span", { class: `live-word ${live}` }, background && background > 0 && atRest ? t("agent_status_background", label, background) : label);
}

/** A day's heading in the session list, as the apps word it: Today, Yesterday, or the date. */
export function dayTitle(seconds: number): string {
  const date = new Date(seconds * 1000);
  const start = (day: Date): number => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();
  const days = Math.round((start(new Date()) - start(date)) / 86_400_000);
  if (days === 0 || days === 1) {
    const words = new Intl.RelativeTimeFormat(dateLocale(), { numeric: "auto" }).format(-days, "day");
    return words.charAt(0).toLocaleUpperCase(dateLocale()) + words.slice(1);
  }
  return date.toLocaleDateString(dateLocale(), { dateStyle: "medium" });
}

/** Puts [nodes] in [parent] in order, leaving those already in place where they are, so the scroll position holds. */
function patch(parent: HTMLElement, nodes: Node[]): void {
  nodes.forEach((node, index) => {
    const at = parent.childNodes[index];
    if (at !== node) parent.insertBefore(node, at ?? null);
  });
  while (parent.childNodes.length > nodes.length) parent.lastChild?.remove();
}

/**
 * The last search of an agent's sessions that finished: coming back from a
 * session it found lands on the same results, as in the apps.
 */
let lastSearch: { key: string; query: string; hits: Map<string, string>; searched: number; total: number } | null = null;

export function sessionsView(hostId: string, kind: string, initialQuery = ""): View {
  const list = h("div", { class: "list" }, spinnerRow(t("agent_web_reading_sessions")));
  const title = h("span", null, agentName(kind));
  const newSession = h("a", { class: "bar-action button-link", href: `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}/new`, hidden: true }, t("agent_new_session"));
  const bar = topBar(t("agent_sessions"), "#/", null, newSession);
  bar.querySelector(".title")?.replaceChildren(title);
  const searchField = h("input", {
    type: "search",
    class: "search-field",
    placeholder: t("agent_search_sessions"),
    "aria-label": t("agent_search_sessions"),
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    enterkeyhint: "search",
    hidden: true,
  });
  const results = h("div", { class: "list results", hidden: true });
  const el = h("div", null, bar, h("main", { class: "page" }, homeTabs(hostId, kind, "sessions"), searchField, results, list));
  const home = `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`;
  const searchKey = `${hostId}/${kind}`;
  let sessions: Session[] = [];
  const resultRows = new Map<string, HTMLElement>();
  let closed = false;

  const maker = sessionRows(hostId, kind, (filled) => {
    for (const session of filled) {
      const at = sessions.findIndex((known) => known.id === session.id);
      // Who runs it is the last look's word.
      if (at >= 0) sessions[at] = { ...session, live: sessions[at].live, background: sessions[at].background };
    }
    if (listed) drawList();
    // A title read now may hold the words looked for.
    if (filled.length > 0 && isSearchable(search.query)) drawResults();
  });

  function sessionRow(session: Session, into: Map<string, HTMLElement>, found?: { query: string; snippet?: string }): HTMLElement {
    const row = maker.row(session, found);
    into.set(session.id, row);
    return row;
  }

  // ---- The list, as the apps lay it out ----

  // "Now" first: the sessions an agent runs, then running agents whose log
  // the list doesn't hold; then the rest by day, a page at a time.
  let listed = false;
  let shown = SESSIONS_PAGE;
  let others: OtherAgent[] = [];
  let herdr = "";
  let hostName = hostId;
  /** Each part of the list by what it shows, so a look that changes nothing changes no row. */
  const parts = new Map<string, { shows: string; el: HTMLElement }>();

  function part(key: string, shows: string, make: () => HTMLElement): HTMLElement {
    const known = parts.get(key);
    if (known?.shows === shows) return known.el;
    if (known) maker.forget(known.el);
    const el = make();
    parts.set(key, { shows, el });
    return el;
  }

  const listRow = (session: Session): HTMLElement =>
    part(`session:${session.id}`, JSON.stringify([session.title, session.details, session.live, session.background ?? 0, session.mtime, session.project]), () =>
      maker.row(session, undefined, true),
    );

  // The next page comes as the end of the rows shown so far scrolls in.
  const moreObserver = new IntersectionObserver(
    (entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      moreObserver.disconnect();
      shown += SESSIONS_PAGE;
      drawList();
    },
    { rootMargin: "400px 0px" },
  );

  function drawList(): void {
    const running = sessions.filter((session) => session.live);
    const older = sessions.filter((session) => !session.live);
    const rest = older.slice(0, shown);
    const nodes: HTMLElement[] = [];
    if (herdr === "missing") {
      nodes.push(
        part("banner", hostName, () =>
          h("div", { class: "card banner" }, h("h2", null, t("agent_mux_tip_missing_title", t("agent_mux_herdr"))), h("p", { class: "banner-body" }, t("agent_keep_body", hostName))),
        ),
      );
    }
    if (running.length + others.length > 0) {
      nodes.push(part("now", "", () => h("div", { class: "section-title" }, t("agent_now"))));
      for (const session of running) nodes.push(listRow(session));
      for (const agent of others) nodes.push(part(`agent:${agent.id}`, JSON.stringify(agent), () => maker.other(agent)));
    }
    if (sessions.length === 0 && others.length === 0) nodes.push(part("empty", "", () => h("div", { class: "empty" }, t("agent_no_sessions"))));
    let day = "";
    for (const session of rest) {
      const title = dayTitle(session.mtime);
      if (title !== day) {
        day = title;
        nodes.push(part(`day:${title}`, "", () => h("div", { class: "section-title" }, title)));
      }
      nodes.push(listRow(session));
    }
    if (older.length > rest.length) {
      nodes.push(
        part(`more:${shown}`, "", () => {
          const more = h("div", { class: "loading more-sessions" }, h("span", { class: "spinner", "aria-hidden": "true" }), t("agent_sessions_loading_more"));
          moreObserver.observe(more);
          return more;
        }),
      );
    }
    patch(list, nodes);
  }

  // Who is working or waiting, looked at again every 3 seconds while the list shows, as in the apps.
  let lookTimer: number | undefined;
  async function look(): Promise<void> {
    lookTimer = undefined;
    if (closed) return;
    if (!document.hidden) {
      try {
        const next = await api<ListLive>("GET", path("hosts", hostId, "agents", kind, "live"));
        if (closed) return;
        herdr = next.herdr;
        others = next.others ?? [];
        for (const session of sessions) {
          const state = next.sessions?.[session.id.toLowerCase()];
          session.live = state?.live ?? null;
          session.background = state?.background ?? null;
        }
        drawList();
      } catch {
        // The next look tries again.
      }
    }
    if (!closed) lookTimer = window.setTimeout(() => void look(), LIST_LOOK_MS);
  }
  // A tab in the background doesn't look; back in front, it looks at once.
  function onVisible(): void {
    if (document.hidden || lookTimer === undefined) return;
    window.clearTimeout(lookTimer);
    void look();
  }
  document.addEventListener("visibilitychange", onVisible);

  // ---- Search ----

  // Titles match at once; the logs are searched on the server once the typing
  // pauses, newest first, a batch at a time, and each batch's matches show as
  // they come.
  const search = {
    query: "",
    /** Sessions whose logs matched, with the words around the match. */
    hits: new Map<string, string>(),
    searched: 0,
    total: 0,
    state: "idle" as "idle" | "running" | "done" | "failed",
    error: "",
    controller: null as AbortController | null,
    timer: undefined as number | undefined,
  };

  const titleMatches = (session: Session, query: string): boolean => Boolean(session.title) && ranges(query, session.title!).length > 0;

  function drawResults(): void {
    const searching = isSearchable(search.query);
    results.hidden = !searching;
    list.hidden = searching;
    if (!searching) return;
    for (const row of resultRows.values()) maker.forget(row);
    resultRows.clear();
    const found = sessions.filter((session) => search.hits.has(session.id) || titleMatches(session, search.query));
    const children: HTMLElement[] = found.map((session) => sessionRow(session, resultRows, { query: search.query, snippet: search.hits.get(session.id) }));
    if (search.state === "running") children.push(spinnerRow(t("agent_search_progress", search.searched, search.total)));
    else if (search.state === "failed") children.push(h("div", { class: "problem" }, t("agent_search_failed", search.error)));
    else if (found.length === 0) children.push(h("div", { class: "empty" }, t("agent_search_none")));
    results.replaceChildren(...children);
  }

  function searchChanged(): void {
    const query = searchField.value.trim();
    if (query === search.query) return;
    search.query = query;
    // The address keeps the words: coming back from a session lands on the same results.
    replaceAddress(query ? `${home}?q=${encodeURIComponent(query)}` : home);
    search.controller?.abort();
    search.controller = null;
    window.clearTimeout(search.timer);
    search.hits = new Map();
    if (!isSearchable(query)) {
      search.state = "idle";
      drawResults();
      return;
    }
    search.state = "running";
    search.searched = 0;
    search.total = sessions.length;
    drawResults();
    search.timer = window.setTimeout(() => void runSearch(query), 400);
  }

  async function runSearch(query: string): Promise<void> {
    const controller = new AbortController();
    search.controller = controller;
    try {
      const response = await fetch(`${path("hosts", hostId, "agents", kind, "search")}?q=${encodeURIComponent(query)}`, {
        credentials: "same-origin",
        headers: { "X-Muxview": "1" },
        signal: controller.signal,
      });
      if (!response.ok || !response.body) {
        const data = await response.json().catch(() => null);
        throw new Error(data?.error ?? t("agent_web_server_answered", response.status));
      }
      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        for (let newline = buffer.indexOf("\n"); newline >= 0; newline = buffer.indexOf("\n")) {
          const line = buffer.slice(0, newline).trim();
          buffer = buffer.slice(newline + 1);
          if (!line || search.query !== query) continue;
          const answer = JSON.parse(line) as { hits?: { id: string; snippet: string }[]; searched?: number; total?: number; done?: boolean; error?: string };
          if (answer.error) {
            search.state = "failed";
            search.error = answer.error;
          } else if (answer.done) {
            search.state = "done";
            lastSearch = { key: searchKey, query, hits: new Map(search.hits), searched: search.searched, total: search.total };
          } else {
            for (const hit of answer.hits ?? []) if (!search.hits.has(hit.id)) search.hits.set(hit.id, hit.snippet);
            search.searched = answer.searched ?? search.searched;
            search.total = answer.total ?? search.total;
          }
          drawResults();
        }
      }
      if (search.query === query && search.state === "running") throw new Error(t("agent_web_connection_closed"));
    } catch (error) {
      if (controller.signal.aborted || search.query !== query) return;
      search.state = "failed";
      search.error = error instanceof Error ? error.message : String(error);
      drawResults();
    } finally {
      if (search.controller === controller) search.controller = null;
    }
  }

  searchField.addEventListener("input", searchChanged);

  void (async () => {
    try {
      const found = await api<{ home: { name: string; path: string }; host?: string; canStart: boolean; sessions: Session[] } & ListLive>(
        "GET",
        path("hosts", hostId, "agents", kind, "sessions"),
      );
      if (closed) return;
      title.textContent = found.home.name;
      newSession.hidden = !found.canStart;
      document.title = `${found.home.name} · Muxview`;
      sessions = found.sessions;
      herdr = found.herdr;
      others = found.others ?? [];
      hostName = found.host ?? hostId;
      listed = true;
      drawList();
      lookTimer = window.setTimeout(() => void look(), LIST_LOOK_MS);
      searchField.hidden = sessions.length === 0 && !initialQuery;
      if (initialQuery.trim()) {
        searchField.value = initialQuery;
        const kept = lastSearch;
        if (kept && kept.key === searchKey && kept.query === initialQuery.trim()) {
          // Back from a session it found: the same results, without searching again.
          Object.assign(search, { query: kept.query, hits: new Map(kept.hits), searched: kept.searched, total: kept.total, state: "done" });
          drawResults();
        } else {
          searchChanged();
        }
      }
    } catch (error) {
      clear(list);
      list.appendChild(problem(error));
    }
  })();

  return {
    el,
    close() {
      closed = true;
      search.controller?.abort();
      window.clearTimeout(search.timer);
      window.clearTimeout(lookTimer);
      document.removeEventListener("visibilitychange", onVisible);
      moreObserver.disconnect();
      maker.close();
    },
  };
}

/** A page of the session list, as in the apps. */
const SESSIONS_PAGE = 50;

/** Between looks at who is working or waiting while a session list shows, as in the apps. */
const LIST_LOOK_MS = 3_000;

// ---- One conversation ----

const outgoingWords: Record<string, string> = {
  waiting: "agent_message_sending",
  sending: "agent_message_sending",
  sent: "agent_message_sent",
  queued: "agent_message_queued",
};

/** The agent's own spinner, as its terminal draws it, and the time between frames. */
const claudeFrames = ["·", "✢", "✳︎", "✶", "✻", "✽"];
const spinners: Record<string, { frames: string[]; ms: number }> = {
  claude: { frames: [...claudeFrames, ...[...claudeFrames].reverse()], ms: 120 },
  codex: { frames: ["•", "◦"], ms: 600 },
  grok: { frames: ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"], ms: 80 },
  agy: { frames: ["⣾", "⣽", "⣻", "⢿", "⡿", "⣟", "⣯", "⣷"], ms: 80 },
};

/** The marks a working line read off the screen starts with; the page draws its own, moving. */
function withoutMark(verb: string): string {
  return verb.replace(/^[·✢*✳✶✻✽•◦∗⠀-⣿︎️\s]+/u, "");
}

/** Claude Code's way of writing a time: "42s", "3m 5s", "1h 2m 3s". */
function claudeDuration(seconds: number): string {
  const ms = seconds * 1000;
  if (ms < 60_000) return ms <= 0 ? "0s" : `${Math.floor(ms / 1000)}s`;
  let days = Math.floor(ms / 86_400_000);
  let hours = Math.floor((ms % 86_400_000) / 3_600_000);
  let minutes = Math.floor((ms % 3_600_000) / 60_000);
  let secs = Math.round((ms % 60_000) / 1000);
  if (secs === 60) { secs = 0; minutes++; }
  if (minutes === 60) { minutes = 0; hours++; }
  if (hours === 24) { hours = 0; days++; }
  if (days > 0) return `${days}d ${hours}h ${minutes}m`;
  if (hours > 0) return `${hours}h ${minutes}m ${secs}s`;
  return `${minutes}m ${secs}s`;
}

/** Codex's: "42s", "1m 05s", "1h 02m 03s". */
function codexDuration(seconds: number): string {
  const pad = (n: number): string => String(n).padStart(2, "0");
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${pad(seconds % 60)}s`;
  return `${Math.floor(seconds / 3600)}h ${pad(Math.floor((seconds % 3600) / 60))}m ${pad(seconds % 60)}s`;
}

/** The working line as the terminal shows it, [later] seconds after it was read. */
export function workingText(working: Working, later: number): string {
  const verb = withoutMark(working.verb ?? working.line);
  if (working.verb === undefined) return verb;
  const parts: string[] = [];
  if (working.elapsed != null) {
    const shown = working.elapsed + Math.max(0, later);
    parts.push(working.codex ? codexDuration(shown) : claudeDuration(shown));
  }
  parts.push(...(working.details ?? []));
  const tail = parts.length === 0
    ? working.trailing ?? null
    : `(${parts.join(working.codex ? " • " : " · ")})` + (working.trailing ? ` · ${working.trailing}` : "");
  return tail ? `${verb} ${tail}` : verb;
}

function nonce(): string {
  // Not crypto.randomUUID: a page served over plain http on a LAN has none.
  const bytes = crypto.getRandomValues(new Uint8Array(9));
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function conversationView(hostId: string, kind: string, sessionId: string, findOnOpen: string | null = null): View {
  const base = path("hosts", hostId, "agents", kind, "sessions", sessionId);
  let items: Item[] = [];
  let head: Head | null = null;
  let streamId: string | null = null;
  let hostName = hostId;
  let closed = false;
  const open: Openings = { runs: new Set(), outputs: new Set() };

  const subtitle = h("span", null, t("agent_web_connecting"));
  const chip = h("span", { class: "chip" });
  let lastLive: Live | null = null;
  // While a switch runs or the agent's picker is open, messages wait: typed
  // into the agent then, they would land in its menu.
  let held = false;
  const switches = switcher({
    base,
    hostId,
    kind,
    hostName: () => hostName,
    live: () => lastLive,
    head: () => head,
    holding(on) {
      held = on;
      if (!on) void pump();
    },
    changed() {
      drawSubtitle();
      drawContinueNotes();
    },
    find: {
      can: () => head !== null && (items.length > 0 || Boolean(head.title)),
      start: () => find.start(),
    },
  });
  const bar = topBar(t("agent_web_conversation"), listBack(`#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`), subtitle, h("span", { class: "bar-end" }, chip, switches.button));
  // A click on a running session's title shows its terminal's status, as in the apps.
  const statusLines = titleStatus(bar, base);
  const continueNotes = h("div", { class: "continue-notes" });

  // The session has no log yet (a terminal started before its first message).
  let noLog = false;
  /** The terminal's screen shows in place of the log there isn't. */
  let mirrored = false;

  /** The model, effort and mode: as the log says, or as a switch from here set them since. */
  function drawSubtitle(): void {
    if (head || noLog) subtitle.textContent = switches.subtitle() ?? head?.run?.label ?? "";
  }

  /** Where Continue reopens the session, and what it adds to the agent's command line. */
  function drawContinueNotes(): void {
    continueNotes.replaceChildren();
    const live = lastLive;
    if (!live || !(live.herdr === "running" || live.herdr === "stopped") || (live.herdr === "running" && live.agent)) return;
    // A session that resumes when a message goes to it has no Continue to explain, as in the apps.
    if (live.resumes) return;
    continueNotes.appendChild(h("div", { class: "live-note" }, t("agent_continue_note", hostName)));
    const summary = startSummary(savedOptions(hostId, kind), kind);
    if (summary) continueNotes.appendChild(h("div", { class: "live-note" }, summary));
  }
  const earlier = h("button", { class: "earlier", hidden: true }, t("agent_web_load_earlier"));
  const rows = h("div", { class: "rows" });
  // After the log's rows: what was typed and is not in the log yet, then
  // the agent at work, as the apps end a conversation.
  const outgoing = h("div", { class: "rows outgoing" });
  const spin = h("span", { class: "spin", "aria-hidden": "true" });
  const workingLine = h("span", { class: "working-line" });
  const workingNotes = h("div", { class: "working-notes" });
  // Claude Code's steps under way stand over its working line, as in the terminal.
  const workingSteps = h("div", { class: "working-steps" });
  const workingRow = h("div", { class: "row working-row", role: "status", dir: "auto", hidden: true }, workingSteps, h("div", { class: "working-head" }, spin, workingLine), workingNotes);
  // Under it, what the agent still runs in the background.
  const backgroundRow = h("div", { class: "row background-work", hidden: true });
  // A terminal with no log shows its screen, as in the apps, with Herdr's
  // hook offered where it would tie the session to its log.
  const mirrorText = h("pre", { class: "screen-text" });
  const hookButton = h("button", { class: "hook-offer", hidden: true }, t("agent_whole_conversation"));
  const mirror = h("div", { class: "screen-mirror", hidden: true }, h("div", { class: "screen-head" }, h("span", null, t("agent_screen_label")), hookButton), mirrorText);
  const status = h("div", { class: "status" }, spinnerRow(t("agent_loading_log")));
  const livePanel = h("div", { class: "live" });
  // No control shows until Herdr has said whether the agent runs.
  const field = h("textarea", { rows: 1, placeholder: t("agent_message", speakerName(kind)), "aria-label": t("agent_message", speakerName(kind)), hidden: true });
  // Its words are its name: Send, or Stop while the agent works and the box is empty.
  const send = h("button", { class: "primary send", hidden: true }, t("agent_send"));
  const resume = h("button", { class: "primary resume", hidden: true }, t("agent_continue"));
  const jump = h("button", { class: "jump", "aria-label": t("agent_web_jump_to_latest"), title: t("agent_web_jump_to_latest"), hidden: true }, "↓");
  // Files go up and their paths into the box (attach.ts); Send waits for them.
  const attacher = attachFiles({
    hostId,
    kind,
    field,
    ready: () => !field.hidden && !box.hidden,
    changed: () => drawSend(),
  });
  const [attachButton] = attacher.controls;
  attachButton.hidden = true;
  const box = h("div", { class: "box" }, ...attacher.controls, field, send, resume);
  const composer = h("div", { class: "composer" }, livePanel, box);
  const main = h("main", { class: "page conversation" }, earlier, rows, mirror, outgoing, workingRow, backgroundRow, status);
  const el = h("div", null, bar, main, jump, composer);

  // ---- Find ----

  // Its bar takes the message box's place; what the agent asks still shows above it.
  // The session was opened from a search: Find runs on its words once the conversation shows.
  let pendingFind = findOnOpen?.trim() ? findOnOpen : null;
  const find = finder({
    items: () => items,
    title: () => head?.title ?? null,
    outgoing: () => [...(head?.queued ?? []), ...outbox.map((message) => message.text), ...local.map((message) => message.text)],
    hasEarlier: () => Boolean(head?.earlier),
    row: (index) => (rows.children[index] as HTMLElement | undefined) ?? null,
    outgoingRow: (index) => (outgoing.children[index] as HTMLElement | undefined) ?? null,
    titleElement: () => bar.querySelector<HTMLElement>(".title"),
    reveal(index, step) {
      // The reader is looking for something: the end lets go of them.
      follow = false;
      const item = items[index];
      if (!item) return;
      let opened = false;
      if ((item.t === "tools" || item.t === "compacted") && !open.runs.has(index)) {
        open.runs.add(index);
        opened = true;
      }
      if (item.t === "tools" && step !== null) {
        const shown = item.steps[step];
        const key = `${index}:${step}`;
        if (shown?.t === "result" && isLongOutput(shown.text) && !open.outputs.has(key)) {
          open.outputs.add(key);
          opened = true;
        }
      }
      if (opened) redraw(index);
    },
    async readEarlier(query) {
      if (!streamId) throw new ApiError(t("agent_web_still_connecting"), 0);
      follow = false;
      await api("POST", path("streams", streamId, "earlier"), { matching: query });
    },
    placeOnScreen() {
      if (follow) return null;
      // The first row whose foot is below the bar.
      const top = bar.getBoundingClientRect().bottom;
      let low = 0;
      let high = rows.children.length - 1;
      let found: number | null = null;
      while (low <= high) {
        const middle = (low + high) >> 1;
        if (rows.children[middle].getBoundingClientRect().bottom > top) {
          found = middle;
          high = middle - 1;
        } else {
          low = middle + 1;
        }
      }
      return found;
    },
    scrollToRect(rect) {
      follow = false;
      const top = bar.getBoundingClientRect().bottom + 8;
      const bottom = composer.getBoundingClientRect().top - 8;
      if (rect.top < top || rect.bottom > bottom) window.scrollTo(0, Math.max(0, window.scrollY + rect.top - (top + (bottom - top) * 0.35)));
      showJump();
    },
    showing(on) {
      // What Continue does goes with the message box it is in.
      box.hidden = on;
      continueNotes.hidden = on;
    },
  });
  composer.appendChild(find.bar);

  // ---- Following the end ----

  // The reader follows the end, as in Messages, until they scroll up
  // themselves; sending a message or the jump button brings them back.
  let follow = true;
  // Where this page last scrolled to follow the end: a scroll there is not the reader's.
  let autoTop = -1;
  const maxTop = (): number => Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
  const atEnd = (): boolean => window.scrollY >= maxTop() - 4;

  function showJump(): void {
    jump.hidden = follow || maxTop() - window.scrollY < 120;
  }

  function toEnd(): void {
    autoTop = maxTop();
    window.scrollTo(0, autoTop);
    showJump();
  }

  function settle(): void {
    if (follow) toEnd();
    else showJump();
  }

  const onScroll = (): void => {
    if (follow && Math.abs(window.scrollY - autoTop) < 2) return;
    follow = atEnd();
    showJump();
  };
  const onWheel = (event: WheelEvent): void => {
    if (event.deltaY < 0 && follow) {
      follow = false;
      showJump();
    }
  };

  // On a phone the keyboard covers the page's foot without making the page
  // shorter (Safari): the composer moves up over it, and the end with it.
  const viewport = window.visualViewport;
  function keyboard(): number {
    if (!viewport || viewport.scale > 1.01) return 0;
    return Math.max(0, Math.round(window.innerHeight - viewport.height - viewport.offsetTop));
  }

  // The page ends above the composer, however tall a dialog or a long
  // message makes it, so the end of the conversation always shows over it.
  function place(): void {
    const covered = keyboard();
    composer.classList.toggle("over-keyboard", covered > 0);
    composer.style.bottom = covered > 0 ? `${covered}px` : "";
    const room = composer.offsetHeight + covered;
    main.style.paddingBottom = `${room + 16}px`;
    jump.style.bottom = `${room + 12}px`;
    settle();
  }

  const fit = new ResizeObserver(place);
  fit.observe(composer);
  // The conversation grows as rows arrive, as a row opens or as the working line changes.
  const grows = new ResizeObserver(() => settle());
  grows.observe(main);
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("wheel", onWheel, { passive: true });
  viewport?.addEventListener("resize", place);
  viewport?.addEventListener("scroll", place);
  jump.addEventListener("click", () => {
    follow = true;
    toEnd();
  });

  // ---- The conversation ----

  function redraw(index: number): void {
    const old = rows.children[index];
    if (old) old.replaceWith(renderItem(items[index], index, open, redraw));
    find.redrawn();
  }

  function applyTranscript(event: TranscriptEvent): void {
    const fromBottom = document.documentElement.scrollHeight - window.scrollY;
    if (event.reset || event.from === 0) {
      // A new reading from the start, or earlier text: rows were added in front.
      if (event.reset) {
        open.runs.clear();
        open.outputs.clear();
      }
      items = event.items;
      rows.replaceChildren(...items.map((item, index) => renderItem(item, index, open, redraw)));
    } else {
      items = items.slice(0, event.from).concat(event.items);
      while (rows.children.length > event.from) rows.lastElementChild?.remove();
      event.items.forEach((item, i) => rows.appendChild(renderItem(item, event.from + i, open, redraw)));
    }
    head = event.head;
    switches.headChanged();
    earlier.hidden = !head.earlier;
    // Still in view after the earlier text came: the next stretch follows.
    if (event.reset || event.from === 0) armEarlier();
    document.title = `${head.title ?? t("agent_web_conversation")} · Muxview`;
    statusLines.title(head.title ?? t("agent_web_conversation"));
    drawSubtitle();
    // The log is here: the screen shown in its place goes.
    drawNoLog();
    outbox = head.outbox ?? [];
    seenRev = Math.max(seenRev, head.rev ?? 0);
    // The stream holds them now, or they are in the log already.
    const held = new Set(outbox.map((message) => message.nonce));
    local = local.filter((message) => !held.has(message.nonce) && !(message.rev !== undefined && message.rev <= seenRev));
    drawOutgoing();
    if (event.reset) window.scrollTo(0, document.documentElement.scrollHeight - fromBottom);
    settle();
    if (pendingFind !== null) {
      const words = pendingFind;
      pendingFind = null;
      find.start(words, false);
    }
  }

  // ---- Messages on their way ----

  interface Typed { nonce: string; text: string; rev?: number }
  /** Typed here, and not yet in the stream's outbox. */
  let local: Typed[] = [];
  /** The stream's messages on their way, as its last reading had them. */
  let outbox: OutboxEntry[] = [];
  let seenRev = 0;
  /** Messages waiting to go to the agent, one at a time and in order. */
  const queue: Typed[] = [];
  let sending = false;
  // The message a session started here was started for: it goes once the
  // agent is at its prompt, after any question it asks first.
  const firstText = takeFirst(`${hostId}/${kind}/${sessionId}`);
  let first: Typed | null = firstText ? { nonce: nonce(), text: firstText } : null;
  if (first) {
    local.push(first);
    drawOutgoing();
  }

  function outgoingRow(text: string, state: string): HTMLElement {
    return h("div", { class: `row user ${state}` }, h("div", { class: "bubble", dir: "auto" }, text), h("div", { class: "meta" }, outgoingWords[state] ? t(outgoingWords[state]) : state));
  }

  function drawOutgoing(): void {
    outgoing.replaceChildren(
      ...(head?.queued ?? []).map((text) => outgoingRow(text, "queued")),
      ...outbox.map((message) => outgoingRow(message.text, message.state)),
      ...local.map((message) => outgoingRow(message.text, "sending")),
    );
    if (outgoing.childElementCount > 0) status.replaceChildren();
    else if (head && items.length === 0) status.replaceChildren(h("div", { class: "empty" }, t("agent_web_nothing_yet")));
    else if (head) status.replaceChildren();
    find.changed();
  }

  function sendNow(): void {
    const text = field.value;
    if (!text.trim() || send.disabled) return;
    if (!lastLive?.agent && lastLive?.resumes) {
      resumeAndSend(text);
      return;
    }
    // The message leaves the box at once and shows at the end of the
    // conversation, marked as on its way, until the agent's log has it.
    // The box is free for the next one.
    const message: Typed = { nonce: nonce(), text };
    local.push(message);
    queue.push(message);
    field.value = "";
    edited();
    follow = true;
    drawOutgoing();
    settle();
    void pump();
  }

  /**
   * A message typed into a session whose idle tab was closed: the session
   * opens again with the start options, then the message goes, once the
   * agent is at its prompt, as in the apps.
   */
  function resumeAndSend(text: string): void {
    const message: Typed = { nonce: nonce(), text };
    first = message;
    local.push(message);
    field.value = "";
    edited();
    follow = true;
    drawOutgoing();
    settle();
    void busy(send, async () => {
      try {
        await api("POST", `${base}/continue`, savedOptions(hostId, kind));
      } catch (error) {
        // Not opened again: the message goes back in the box.
        if (first === message) first = null;
        local = local.filter((typed) => typed !== message);
        drawOutgoing();
        if (!field.value.trim()) {
          field.value = text;
          edited();
        }
        throw error;
      } finally {
        drawSend();
      }
    });
  }

  async function pump(): Promise<void> {
    if (sending || held) return;
    sending = true;
    try {
      while (queue.length > 0 && !closed && !held) {
        const message = queue[0];
        try {
          const reply = await api<{ rev?: number | null }>("POST", `${base}/send`, { text: message.text, stream: streamId, nonce: message.nonce });
          queue.shift();
          if (reply.rev == null || reply.rev <= seenRev) local = local.filter((m) => m !== message);
          else message.rev = reply.rev;
        } catch (error) {
          const code = error instanceof ApiError ? error.code : undefined;
          if (code === "agent_blocked" && message === firstSent) {
            // A question came up first; the message waits for its answer.
            queue.shift();
            first = message;
            drawOutgoing();
            continue;
          }
          // What did not go out goes back in the box, ahead of anything typed since.
          const unsent = queue.splice(0);
          local = local.filter((m) => !unsent.includes(m));
          const back = unsent.map((m) => m.text).join("\n");
          field.value = field.value.trim() ? `${back}\n${field.value}` : back;
          edited();
          // Blocked: a question came up first, and shows.
          if (code === "input_not_empty" && kind === "claude") toast(t("agent_input_not_empty"));
          else if (code !== "agent_blocked") toast(error instanceof Error ? error.message : String(error));
        }
        drawOutgoing();
      }
    } finally {
      sending = false;
    }
  }

  // ---- The agent, live ----

  let firstSent: Typed | null = null;
  let working: Working | null = null;
  let workingAt = 0;
  let isWorking = false;
  const spinner = spinners[kind] ?? spinners.claude;
  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  let frame = 0;
  let shownSeconds = -1;

  function drawWorking(): void {
    workingRow.hidden = !isWorking;
    if (!isWorking) return;
    const later = Math.floor((performance.now() - workingAt) / 1000);
    if (later === shownSeconds && workingLine.textContent) return;
    shownSeconds = later;
    // Without a line read off the screen, the apps' own word.
    workingLine.textContent = working ? workingText(working, later) : t("agent_working");
  }

  /**
   * What the agent still runs in the background, as the apps list it under
   * the conversation: a heading, then a line each.
   */
  function drawBackground(work: Background | null): void {
    const lines: string[] = [];
    if (work) {
      for (const agent of work.agents ?? []) lines.push([agent.name, agent.activity, agent.elapsed].filter(Boolean).join(" · "));
      const count = t("agent_background_shells", work.shells);
      if (kind === "codex") {
        // Codex's `/ps` names them; until it has, how to ask.
        if (work.commands) lines.push(count + " · " + work.commands.join(", "));
        else lines.push(count, t("agent_codex_background_hint"));
      } else if (work.shells > 0) {
        lines.push(work.titles?.length ? count + " · " + work.titles.join(", ") : count);
      }
    }
    backgroundRow.hidden = lines.length === 0;
    backgroundRow.replaceChildren(...(lines.length ? [h("div", { class: "background-title" }, t("agent_background")), ...lines.map((line) => h("div", null, line))] : []));
  }

  function drawWorkingNotes(): void {
    workingSteps.replaceChildren(
      ...(working?.steps ?? []).map((step) =>
        h("div", { class: "working-step" }, h("div", { class: "step-title" }, step.title), ...step.under.map((line) => h("div", { class: "step-under" }, line))),
      ),
    );
    workingNotes.replaceChildren(...(working ? [...working.progress, ...working.notes] : []).map((line) => h("div", { class: "working-note" }, line)));
  }

  const ticker = window.setInterval(() => {
    if (!isWorking) return;
    if (!still.matches) {
      frame = (frame + 1) % spinner.frames.length;
      spin.textContent = spinner.frames[frame];
    }
    drawWorking();
  }, spinner.ms);
  spin.textContent = spinner.frames[spinner.frames.length - 1];

  function applyLive(next: Live): void {
    const previous = lastLive;
    lastLive = next;
    livePanel.replaceChildren();
    const running = next.herdr === "running" && next.agent;
    chip.className = "chip " + (running ? (next.status ?? "") : "off");
    chip.textContent = running
      ? statusWord(next.status)
      : t(({ running: "agent_web_not_running", stopped: "agent_web_not_running", missing: "agent_web_history_only", off: "agent_web_history_only" } as Record<string, string>)[next.herdr] ?? "agent_web_herdr_unreachable");
    isWorking = Boolean(running && next.status === "working");
    working = isWorking ? next.working ?? null : null;
    workingAt = performance.now();
    shownSeconds = -1;
    drawWorking();
    drawWorkingNotes();
    drawBackground(running ? next.background ?? null : null);
    if (next.dialog) {
      const dialog = next.dialog;
      livePanel.appendChild(
        h(
          "div",
          { class: "dialog" },
          h("pre", null, dialog.text),
          h(
            "div",
            { class: "keys" },
            dialog.keys.map((key) => {
              const button: HTMLButtonElement = h(
                "button",
                {
                  class: "key",
                  onclick: () => {
                    // Claude Code's `c` copies to the clipboard of the computer it runs on; from here it goes to this one's.
                    if (key.key === "copy") void copied(button, dialog.answer ?? "");
                    else void busy(button, () => api("POST", `${base}/keys`, { key: key.key, stream: streamId }));
                  },
                },
                key.label,
              );
              return button;
            }),
          ),
        ),
      );
    }
    if (next.herdr === "unreachable" && next.error) livePanel.appendChild(h("div", { class: "working-note", dir: "auto" }, next.error));
    if (next.herdr === "missing") livePanel.appendChild(h("div", { class: "working-note" }, t("agent_web_herdr_missing_note")));
    if (next.herdr === "off") livePanel.appendChild(h("div", { class: "working-note" }, t("agent_web_herdr_off_note")));
    const canResume = (next.herdr === "running" || next.herdr === "stopped") && !running;
    // A session whose idle tab this server closed keeps its box: a message resumes it.
    const resumes = canResume && Boolean(next.resumes);
    resume.hidden = !canResume || resumes;
    livePanel.appendChild(continueNotes);
    drawContinueNotes();
    if (first && running && (next.status === "idle" || next.status === "done") && !next.dialog) {
      firstSent = first;
      first = null;
      queue.push(firstSent);
      void pump();
    }
    statusLines.running(Boolean(running));
    const typing = Boolean(running) || resumes;
    const appears = field.hidden && typing;
    field.hidden = !typing;
    // A draft of several lines gets its height once the box shows.
    if (appears) grow();
    attachButton.hidden = !typing;
    send.hidden = !typing;
    drawSend();
    switches.liveChanged(previous, next);
    drawNoLog();
    settle();
  }

  /**
   * A session with no log: the terminal's screen where there is one to show
   * (a question card already shows the part of it that matters), else a word
   * that there is no log yet.
   */
  function drawNoLog(missing = false): void {
    const live = lastLive;
    // The rows tell whether there is a log: a message sent from here brings a head without one.
    const screen = noLog && items.length === 0 && live?.screen && !live.dialog ? live.screen : null;
    const shows = screen !== null;
    mirror.hidden = !shows;
    // What is sent shows on the screen itself, as in the apps; no log will ever confirm it.
    outgoing.hidden = shows;
    if (screen !== null) {
      if (mirrorText.textContent !== screen) mirrorText.textContent = screen;
      hookButton.hidden = !live?.offerHook;
    }
    // The word that there is no log gives way to the screen, and comes back without it.
    if ((missing || shows !== mirrored) && noLog && items.length === 0 && outgoing.childElementCount === 0) {
      status.replaceChildren(...(shows ? [] : [h("div", { class: "empty" }, t("agent_web_no_log_yet"))]));
    }
    mirrored = shows;
  }

  // Herdr's hook changes the agent's settings on the host: nothing is written
  // before the person has read what changes and said yes.
  hookButton.addEventListener("click", () => {
    const words = t(kind === "codex" ? "agent_link_ask_codex" : "agent_link_ask_claude", hostName);
    modal(t("agent_link_ask_title", agentName(kind)), h("p", null, words), [
      { label: t("agent_cancel") },
      {
        label: t("agent_install"),
        primary: true,
        act: () =>
          void busy(hookButton, async () => {
            await api("POST", `${base}/integration`, {});
            hookButton.hidden = true;
            modal(null, h("p", null, t("agent_link_done")), [{ label: t("agent_ok"), primary: true }]).showModal();
          }),
      },
    ]).showModal();
  });

  /** Copies a side answer here, and shows ✓ on its key for a moment, as the apps do. */
  async function copied(button: HTMLButtonElement, text: string): Promise<void> {
    if (!text || !(await copyText(text))) return;
    const label = button.textContent;
    button.textContent = "✓";
    window.setTimeout(() => (button.textContent = label), 1500);
  }

  // While a dialog waits, words typed would land in it: its keys answer it.
  // A file still going up has no path in the message yet.
  function sendBlocked(): boolean {
    return Boolean(lastLive?.dialog) || attacher.uploading();
  }

  /** While the agent works and the box is empty, Send stops the turn (Esc), as in the apps. */
  function stops(): boolean {
    return !field.value.trim() && lastLive?.herdr === "running" && Boolean(lastLive.agent) && lastLive.status === "working";
  }

  function drawSend(): void {
    const stopping = stops();
    const word = t(stopping ? "agent_stop" : "agent_send");
    if (send.textContent !== word) {
      send.textContent = word;
      send.setAttribute("aria-label", word);
    }
    send.classList.toggle("stopping", stopping);
    send.disabled = sendBlocked() || (!stopping && !field.value.trim());
  }

  function grow(): void {
    field.style.height = "auto";
    field.style.height = Math.min(field.scrollHeight, window.innerHeight * 0.4) + "px";
  }

  // What is typed and not sent stays with the session, under the id it was
  // opened by, as in the apps; a session started here with its first message has none yet.
  let draftId = sessionId;
  if (!firstText) field.value = draft(hostId, kind, draftId);

  /** The box changed, by typing or from here: it fits its text, which is kept as the session's draft. */
  function edited(): void {
    grow();
    setDraft(hostId, kind, draftId, field.value);
    drawSend();
  }

  // Enter sends where there is a keyboard to hold Shift on; on a phone it
  // starts a new line, and the Send button sends.
  const enterSends = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  // Commands, files and Claude Code's suggestion (completion.ts); its keys go first.
  const completer = attachCompletion({ field, composer, box, base, kind, send: sendNow, grow: edited, keyboard: enterSends, sendButton: send });
  field.addEventListener("input", edited);
  field.addEventListener("keydown", (event) => {
    if (enterSends && event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      sendNow();
    }
  });
  send.addEventListener("click", () => {
    if (stops()) void busy(send, () => api("POST", `${base}/stop`, { stream: streamId }));
    else sendNow();
  });
  resume.addEventListener("click", () =>
    void busy(resume, async () => {
      // A log written this recently may still be open in another terminal.
      const mtime = head?.mtime;
      if (mtime && Date.now() / 1000 - mtime < 30 * 60) {
        const body = t("agent_continue_recent_body", relativeTime(mtime, true), agentName(kind));
        if (!window.confirm(`${t("agent_continue_recent_title")}\n\n${body}`)) return;
      }
      await api("POST", `${base}/continue`, savedOptions(hostId, kind));
    }),
  );
  function loadEarlier(asked: boolean): void {
    void busy(earlier, async () => {
      if (!streamId) throw new ApiError(t("agent_web_still_connecting"), 0);
      // The reader wants what came before: the end lets go of them.
      if (asked) follow = false;
      await api("POST", path("streams", streamId, "earlier"));
    });
  }
  earlier.addEventListener("click", () => loadEarlier(true));
  // Near the top, earlier text loads by itself once its row has stayed in view
  // a moment, as in the apps: the page goes to the end first, and a row merely
  // drawn on the way there is not enough.
  let earlierInView = false;
  let earlierTimer = 0;
  function armEarlier(): void {
    window.clearTimeout(earlierTimer);
    if (!earlierInView) return;
    earlierTimer = window.setTimeout(() => {
      if (earlierInView && !earlier.hidden && !earlier.classList.contains("busy") && streamId) loadEarlier(false);
    }, 350);
  }
  const earlierWatch = new IntersectionObserver((entries) => {
    earlierInView = entries.some((entry) => entry.isIntersecting);
    armEarlier();
  });
  earlierWatch.observe(earlier);

  // The browser connects again by itself after a drop, naming the stream it
  // had: the server goes on with it and sends the conversation whole again.
  const source = new EventSource(`${base}/events`);
  source.addEventListener("hello", (event) => {
    const hello = JSON.parse((event as MessageEvent).data);
    streamId = hello.stream;
    hostName = hello.host ?? hostId;
  });
  source.addEventListener("session", (event) => {
    const id = JSON.parse((event as MessageEvent).data).id as string;
    // The terminal started here has its session now: the address names it, and its draft goes there.
    moveDraft(hostId, kind, draftId, id);
    draftId = id;
    replaceAddress(`#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}/${encodeURIComponent(id)}`);
  });
  source.addEventListener("moved", (event) => {
    const id = JSON.parse((event as MessageEvent).data).id as string;
    // A /new or /clear sent from here began another conversation: it takes
    // this one's place, as in the apps, and this one stays in the list.
    // What was typed since goes along, as the apps keep their box.
    moveDraft(hostId, kind, draftId, id);
    replaceWith(`#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}/${encodeURIComponent(id)}`);
  });
  source.addEventListener("transcript", (event) => applyTranscript(JSON.parse((event as MessageEvent).data)));
  // Claude Code put a message stopped before its answer back in its own box:
  // it comes back to this one, to fix and send again, as at the desk.
  source.addEventListener("takeBack", (event) => {
    const text = JSON.parse((event as MessageEvent).data).text as string;
    if (field.hidden || field.value.trim()) return;
    field.value = text;
    edited();
    void api("POST", `${base}/took-back`, { stream: streamId, text }).catch(() => {});
  });
  // The answer to a read further back, after the rows it read.
  source.addEventListener("earlier", (event) => {
    const answer = JSON.parse((event as MessageEvent).data) as { found: boolean; error?: string | null };
    find.earlierRead(answer.found, answer.error ?? null);
  });
  source.addEventListener("live", (event) => applyLive(JSON.parse((event as MessageEvent).data)));
  source.addEventListener("live", (event) => {
    const next = JSON.parse((event as MessageEvent).data) as Live;
    completer.live(next.herdr === "running" && Boolean(next.agent), next.status);
  });
  source.addEventListener("missing", () => {
    noLog = true;
    drawSubtitle();
    drawNoLog(true);
  });
  source.addEventListener("problem", (event) => {
    const message = JSON.parse((event as MessageEvent).data).error as string;
    status.replaceChildren(problem(message));
  });
  source.onerror = () => {
    if (closed) return;
    // A signed-out page goes to sign-in.
    subtitle.textContent = t("agent_web_reconnecting");
    void api("GET", "/api/me").then((me: unknown) => {
      if (!(me as { signedIn: boolean }).signedIn) location.hash = "#/";
    }).catch(() => {});
  };
  source.onopen = () => {
    drawSubtitle();
  };

  // ⌘F (Ctrl+F elsewhere) opens Find, as in the apps with a keyboard; a
  // second one in Find's own field is the browser's.
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  const onKey = (event: KeyboardEvent): void => {
    if ((mac ? event.metaKey : event.ctrlKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "f") {
      if (!head || (find.active() && find.bar.contains(document.activeElement))) return;
      event.preventDefault();
      find.start();
      return;
    }
    find.key(event);
  };
  window.addEventListener("keydown", onKey);

  return {
    el,
    close() {
      closed = true;
      source.close();
      switches.close();
      find.end();
      window.removeEventListener("keydown", onKey);
      completer.dispose();
      attacher.dispose();
      fit.disconnect();
      grows.disconnect();
      clearInterval(ticker);
      earlierWatch.disconnect();
      window.clearTimeout(earlierTimer);
      statusLines.close();
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("wheel", onWheel);
      viewport?.removeEventListener("resize", place);
      viewport?.removeEventListener("scroll", place);
    },
  };
}
