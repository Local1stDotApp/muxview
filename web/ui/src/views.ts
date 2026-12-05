// The page's screens: sign-in, the hosts and their agents, an agent's
// sessions, and one conversation followed live.

import { api, ApiError, path } from "./api";
import type { Head, HostAgents, Host, Item, Live, Session, TranscriptEvent } from "./api";
import { busy, clear, h, relativeTime } from "./dom";
import { renderItem } from "./render";
import type { Openings } from "./render";

export interface View {
  el: HTMLElement;
  close(): void;
}

function topBar(title: string, back: string | null, subtitle?: HTMLElement | string | null, trailing?: HTMLElement | null): HTMLElement {
  return h(
    "header",
    { class: "bar" },
    back ? h("a", { class: "back", href: back, "aria-label": "Back" }, "‹") : h("span", { class: "back-space" }),
    h("div", { class: "titles" }, h("div", { class: "title" }, title), subtitle ? h("div", { class: "subtitle" }, subtitle) : null),
    trailing ?? h("span", { class: "back-space" }),
  );
}

function spinnerRow(text: string): HTMLElement {
  return h("div", { class: "loading" }, h("span", { class: "spinner", "aria-hidden": "true" }), text);
}

function problem(error: unknown): HTMLElement {
  return h("div", { class: "problem" }, error instanceof Error ? error.message : String(error));
}

// ---- Sign-in ----

export function signInView(done: () => void): View {
  const input = h("input", { type: "password", autocomplete: "current-password", placeholder: "Token", "aria-label": "Token" });
  const button = h("button", { class: "primary", type: "submit" }, "Sign In");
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
    h("p", null, "Enter the token the server was started with (MUXVIEW_TOKEN), or the one it printed when it started."),
    input,
    button,
  );
  setTimeout(() => input.focus(), 0);
  return { el: h("main", { class: "page narrow" }, form), close() {} };
}

// ---- Hosts ----

const herdrWords: Record<string, string> = {
  running: "Herdr is running",
  stopped: "Herdr is installed but not running",
  missing: "Herdr is not installed: history only",
  unreachable: "Couldn't ask Herdr",
  off: "History only",
};

export function hostsView(): View {
  const list = h("div", { class: "list" }, spinnerRow("Loading hosts…"));
  const el = h("div", null, topBar("Muxview", null), h("main", { class: "page" }, list));
  void (async () => {
    try {
      const { hosts } = await api<{ hosts: Host[] }>("GET", "/api/hosts");
      clear(list);
      if (hosts.length === 0) list.appendChild(h("div", { class: "empty" }, "No hosts in the config file."));
      for (const host of hosts) list.appendChild(hostCard(host));
    } catch (error) {
      clear(list);
      list.appendChild(problem(error));
    }
  })();
  return { el, close() {} };
}

function hostCard(host: Host): HTMLElement {
  const body = h("div", { class: "card-body" }, spinnerRow(`Looking for agents on ${host.name}…`));
  const status = h("span", { class: "card-status" });
  const card = h("section", { class: "card" }, h("h2", null, host.name, status), body);
  void (async () => {
    try {
      const found = await api<HostAgents>("GET", path("hosts", host.id, "agents"));
      status.textContent = herdrWords[found.herdr] ?? found.herdr;
      clear(body);
      if (found.homes.length === 0) body.appendChild(h("div", { class: "empty" }, "No agent folders found on this host."));
      for (const home of found.homes) {
        const running = found.agents.filter((agent) => agent.kind === home.kind).length;
        body.appendChild(
          h(
            "a",
            { class: "item", href: `#/h/${encodeURIComponent(host.id)}/${encodeURIComponent(home.kind)}` },
            h("div", { class: "item-main" }, h("div", { class: "item-title" }, home.name), h("div", { class: "item-sub" }, home.path)),
            h("div", { class: "item-side" }, running > 0 ? h("span", { class: "badge live" }, `${running} running`) : null, home.installed ? null : h("span", { class: "badge" }, "Not on PATH")),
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

const statusWords: Record<string, string> = {
  working: "Working",
  blocked: "Waiting for you",
  idle: "Ready",
  done: "Ready",
  unknown: "Running",
};

export function sessionsView(hostId: string, kind: string): View {
  const list = h("div", { class: "list" }, spinnerRow("Reading sessions…"));
  const title = h("span", null, "Sessions");
  const bar = topBar("Sessions", "#/", null);
  bar.querySelector(".title")?.replaceChildren(title);
  const el = h("div", null, bar, h("main", { class: "page" }, list));
  const rows = new Map<string, HTMLElement>();
  const wanted = new Set<string>();
  let timer: number | undefined;
  let closed = false;

  // Titles for rows that scroll into view, a batch at a time.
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
      for (const session of sessions) rows.get(session.id)?.replaceWith(sessionRow(session));
    } catch {
      // The rows keep their file names; a later scroll asks again.
    }
    if (wanted.size > 0 && !closed) timer = window.setTimeout(fetchDetails, 150);
  }

  function sessionRow(session: Session): HTMLElement {
    const row = h(
      "a",
      { class: "item", href: `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}/${encodeURIComponent(session.id)}`, "data-id": session.id },
      h(
        "div",
        { class: "item-main" },
        h("div", { class: "item-title" + (session.title ? "" : " muted") }, session.title ?? session.id),
        h("div", { class: "item-sub" }, [session.cwd, relativeTime(session.mtime)].filter(Boolean).join(" · ")),
      ),
      h("div", { class: "item-side" }, session.live ? h("span", { class: `badge live ${session.live}` }, statusWords[session.live] ?? session.live) : null),
    );
    rows.set(session.id, row);
    if (!session.details) observer.observe(row);
    return row;
  }

  void (async () => {
    try {
      const found = await api<{ home: { name: string; path: string }; sessions: Session[] }>("GET", path("hosts", hostId, "agents", kind, "sessions"));
      title.textContent = found.home.name;
      document.title = `${found.home.name} · Muxview`;
      clear(list);
      if (found.sessions.length === 0) list.appendChild(h("div", { class: "empty" }, "No sessions yet."));
      for (const session of found.sessions) list.appendChild(sessionRow(session));
    } catch (error) {
      clear(list);
      list.appendChild(problem(error));
    }
  })();

  return {
    el,
    close() {
      closed = true;
      observer.disconnect();
      if (timer !== undefined) clearTimeout(timer);
    },
  };
}

// ---- One conversation ----

export function conversationView(hostId: string, kind: string, sessionId: string): View {
  const base = path("hosts", hostId, "agents", kind, "sessions", sessionId);
  let items: Item[] = [];
  let head: Head | null = null;
  let streamId: string | null = null;
  let closed = false;
  const open: Openings = { runs: new Set(), outputs: new Set() };

  const subtitle = h("span", null, "Connecting…");
  const chip = h("span", { class: "chip" });
  const bar = topBar("Conversation", `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`, subtitle, chip);
  const earlier = h("button", { class: "earlier", hidden: true }, "Load earlier");
  const rows = h("div", { class: "rows" });
  const queued = h("div", { class: "queued" });
  const status = h("div", { class: "status" }, spinnerRow("Reading the session…"));
  const livePanel = h("div", { class: "live" });
  // No control shows until Herdr has said whether the agent runs.
  const field = h("textarea", { rows: 1, placeholder: "Message", "aria-label": "Message", hidden: true });
  const send = h("button", { class: "primary send", "aria-label": "Send", hidden: true }, "Send");
  const stop = h("button", { class: "stop", hidden: true }, "Stop");
  const resume = h("button", { class: "primary resume", hidden: true }, "Continue in Herdr");
  const composer = h("div", { class: "composer" }, livePanel, h("div", { class: "box" }, field, stop, send, resume));
  const main = h("main", { class: "page conversation" }, earlier, rows, queued, status);
  const el = h("div", null, bar, main, composer);

  const nearBottom = (): boolean => window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 80;
  const toBottom = (): void => window.scrollTo(0, document.documentElement.scrollHeight);

  function redraw(index: number): void {
    const old = rows.children[index];
    if (old) old.replaceWith(renderItem(items[index], index, open, redraw));
  }

  function applyTranscript(event: TranscriptEvent): void {
    const following = nearBottom();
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
    earlier.hidden = !head.earlier;
    document.title = `${head.title ?? "Conversation"} · Muxview`;
    bar.querySelector(".title")!.textContent = head.title ?? "Conversation";
    subtitle.textContent = head.run?.label ?? "";
    queued.replaceChildren(...head.queued.map((text) => h("div", { class: "row user queued-row" }, h("div", { class: "bubble" }, text), h("div", { class: "meta" }, "Queued"))));
    status.replaceChildren();
    if (items.length === 0) status.appendChild(h("div", { class: "empty" }, "Nothing in this session yet."));
    if (event.reset) window.scrollTo(0, document.documentElement.scrollHeight - fromBottom);
    else if (following) toBottom();
  }

  function applyLive(next: Live): void {
    const following = nearBottom();
    livePanel.replaceChildren();
    const running = next.herdr === "running" && next.agent;
    chip.className = "chip " + (running ? (next.status ?? "") : "off");
    chip.textContent = running
      ? (statusWords[next.status ?? "unknown"] ?? next.status ?? "")
      : ({ running: "Not running", stopped: "Not running", missing: "History only", off: "History only" } as Record<string, string>)[next.herdr] ?? "Herdr unreachable";
    if (next.working) {
      livePanel.appendChild(
        h(
          "div",
          { class: "working" },
          // The line carries the agent's own spinner mark ("✻ Cooking… (3s · ↓ 120 tokens)").
          h("div", { class: "working-line" }, next.working.line),
          [...next.working.progress, ...next.working.notes].map((line) => h("div", { class: "working-note" }, line)),
        ),
      );
    }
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
              const button: HTMLButtonElement = h("button", { class: "key", onclick: () => void busy(button, () => api("POST", `${base}/keys`, { key: key.key })) }, key.label);
              return button;
            }),
          ),
        ),
      );
    }
    if (next.herdr === "unreachable" && next.error) livePanel.appendChild(h("div", { class: "working-note" }, next.error));
    if (next.herdr === "missing") livePanel.appendChild(h("div", { class: "working-note" }, "Herdr is not installed on this host, so only the history shows."));
    if (next.herdr === "off") livePanel.appendChild(h("div", { class: "working-note" }, "History only: Herdr is off for this host in the config."));
    const canResume = (next.herdr === "running" || next.herdr === "stopped") && !running;
    resume.hidden = !canResume;
    field.hidden = !running;
    send.hidden = !running;
    stop.hidden = !(running && next.status === "working");
    // While a dialog waits, words typed would land in it: its keys answer it.
    send.disabled = Boolean(next.dialog);
    if (following) toBottom();
  }

  function sendNow(): void {
    const text = field.value;
    if (!text.trim() || send.disabled) return;
    void busy(send, async () => {
      await api("POST", `${base}/send`, { text });
      // Cleared once the words are on their way; on a failure they stay.
      if (field.value === text) field.value = "";
      grow();
    });
  }

  function grow(): void {
    field.style.height = "auto";
    field.style.height = Math.min(field.scrollHeight, window.innerHeight * 0.4) + "px";
  }

  // The page ends above the composer, however tall a dialog makes it, so
  // the end of the conversation can always be scrolled into view.
  const fit = new ResizeObserver(() => {
    const following = nearBottom();
    main.style.paddingBottom = `${composer.offsetHeight + 16}px`;
    if (following) toBottom();
  });
  fit.observe(composer);

  // Enter sends where there is a keyboard to hold Shift on; on a phone it
  // starts a new line, and the Send button sends.
  const enterSends = window.matchMedia("(hover: hover) and (pointer: fine)").matches;
  field.addEventListener("input", grow);
  field.addEventListener("keydown", (event) => {
    if (enterSends && event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      sendNow();
    }
  });
  send.addEventListener("click", sendNow);
  stop.addEventListener("click", () => void busy(stop, () => api("POST", `${base}/stop`)));
  resume.addEventListener("click", () => void busy(resume, () => api("POST", `${base}/continue`)));
  earlier.addEventListener("click", () =>
    void busy(earlier, async () => {
      if (!streamId) throw new ApiError("Still connecting", 0);
      await api("POST", path("streams", streamId, "earlier"));
    }),
  );

  const source = new EventSource(`${base}/events`);
  source.addEventListener("hello", (event) => {
    streamId = JSON.parse((event as MessageEvent).data).stream;
  });
  source.addEventListener("transcript", (event) => applyTranscript(JSON.parse((event as MessageEvent).data)));
  source.addEventListener("live", (event) => applyLive(JSON.parse((event as MessageEvent).data)));
  source.addEventListener("missing", () => {
    status.replaceChildren(h("div", { class: "empty" }, "This session has no log yet."));
  });
  source.addEventListener("problem", (event) => {
    const message = JSON.parse((event as MessageEvent).data).error as string;
    status.replaceChildren(problem(message));
  });
  source.onerror = () => {
    if (closed) return;
    // The browser connects again by itself; the server sends the session
    // whole again then. A signed-out page goes to sign-in.
    subtitle.textContent = "Reconnecting…";
    void api("GET", "/api/me").then((me: unknown) => {
      if (!(me as { signedIn: boolean }).signedIn) location.hash = "#/";
    }).catch(() => {});
  };
  source.onopen = () => {
    if (head) subtitle.textContent = head.run?.label ?? "";
  };

  return {
    el,
    close() {
      closed = true;
      source.close();
      fit.disconnect();
    },
  };
}
