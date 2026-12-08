// An agent's projects, as the apps' Projects tab lists them: each folder its
// sessions ran in, the newest first, with how many ran there. A project
// opens to New session in its folder, then its sessions.

import { api, path } from "./api";
import type { Session } from "./api";
import { clear, h, relativeTime } from "./dom";
import { t, tn } from "./l10n";
import { shown } from "./start";
import { homeTabs, problem, sessionRows, spinnerRow, topBar } from "./views";
import type { View } from "./views";

interface Project { key: string; name: string; cwd: string | null; count: number; mtime: number }
interface Projects { home: { name: string }; canStart: boolean; homeFolder: string; projects: Project[] }
interface OneProject { home: { name: string }; canStart: boolean; homeFolder: string; project: Project; sessions: Session[] }

export function projectsRoute(hostId: string, kind: string, key: string | null): View {
  return key === null ? projectsView(hostId, kind) : projectView(hostId, kind, key);
}

const homeOf = (hostId: string, kind: string): string => `#/h/${encodeURIComponent(hostId)}/${encodeURIComponent(kind)}`;

function projectsView(hostId: string, kind: string): View {
  const home = homeOf(hostId, kind);
  const list = h("div", { class: "list" }, spinnerRow(t("agent_web_reading_sessions")));
  const title = h("span", null, "");
  const newSession = h("a", { class: "bar-action button-link", href: `${home}/new`, hidden: true }, t("agent_new_session"));
  const bar = topBar(t("agent_projects"), "#/", null, newSession);
  bar.querySelector(".title")?.replaceChildren(title);
  const el = h("div", null, bar, h("main", { class: "page" }, homeTabs(hostId, kind, "projects"), list));

  void (async () => {
    try {
      const found = await api<Projects>("GET", path("hosts", hostId, "agents", kind, "projects"));
      title.textContent = found.home.name;
      document.title = `${t("agent_projects")} · ${found.home.name} · Muxview`;
      newSession.hidden = !found.canStart;
      clear(list);
      if (found.projects.length === 0) list.appendChild(h("div", { class: "empty" }, t("agent_no_sessions")));
      for (const project of found.projects) {
        list.appendChild(
          h(
            "a",
            { class: "item project", href: `${home}/projects/${encodeURIComponent(project.key)}` },
            h(
              "div",
              { class: "item-main" },
              h("div", { class: "item-title" }, project.name),
              h("div", { class: "item-sub" }, [project.cwd ? shown(project.cwd, found.homeFolder) : null, relativeTime(project.mtime)].filter(Boolean).join(" · ")),
            ),
            h("div", { class: "item-side count", "aria-label": tn("agent_session_count", project.count) }, String(project.count)),
          ),
        );
      }
    } catch (error) {
      clear(list);
      list.appendChild(problem(error));
    }
  })();

  return { el, close() {} };
}

function projectView(hostId: string, kind: string, key: string): View {
  const home = homeOf(hostId, kind);
  const body = h("div", null, spinnerRow(t("agent_web_reading_sessions")));
  const bar = topBar(t("agent_projects"), `${home}/projects`, null, null);
  const el = h("div", null, bar, h("main", { class: "page" }, body));
  const rows = new Map<string, HTMLElement>();
  const maker = sessionRows(
    hostId,
    kind,
    (filled) => {
      for (const session of filled) {
        const old = rows.get(session.id);
        if (!old) continue;
        const next = maker.row(session);
        rows.set(session.id, next);
        old.replaceWith(next);
      }
    },
    false,
  );

  void (async () => {
    try {
      const found = await api<OneProject>("GET", `${path("hosts", hostId, "agents", kind, "project")}?key=${encodeURIComponent(key)}`);
      const project = found.project;
      bar.querySelector(".title")!.textContent = project.name;
      if (project.cwd) bar.querySelector(".titles")!.appendChild(h("div", { class: "subtitle" }, shown(project.cwd, found.homeFolder)));
      document.title = `${project.name} · ${found.home.name} · Muxview`;
      const list = h("div", { class: "list" });
      for (const session of found.sessions) {
        const row = maker.row(session);
        rows.set(session.id, row);
        list.appendChild(row);
      }
      // The apps also show the folder in the file manager; the page has none.
      const start = found.canStart && project.cwd
        ? h(
            "div",
            { class: "row-group" },
            h(
              "a",
              { class: "nav-row", href: `${home}/new?project=${encodeURIComponent(project.cwd)}` },
              h("span", { class: "nav-text" }, h("span", { class: "nav-title" }, t("agent_new_session"))),
              h("span", { class: "nav-more", "aria-hidden": "true" }, "›"),
            ),
          )
        : null;
      body.replaceChildren(...(start ? [start] : []), h("div", { class: "section-title" }, tn("agent_session_count", found.sessions.length)), list);
    } catch (error) {
      body.replaceChildren(problem(error));
    }
  })();

  return {
    el,
    close() {
      maker.close();
    },
  };
}
