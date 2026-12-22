// The page's frame: sign-in, then on a phone one page at a time, drilled
// into and back out of; on a wide window a sidebar with the hosts, an
// agent's sessions, projects and Setup, beside the page picked there.

import { useCallback, useEffect, useLayoutEffect, useMemo, useState } from "react";
import { I18nProvider } from "react-aria-components";
import { api, onSignedOut, path } from "../core/api";
import { connectDrafts, readDrafts } from "../core/drafts";
import { t } from "../core/l10n";
import { clearToasts } from "../core/toast";
import { discardAndLeave, isHome, keepEditing, lastMove, parseRoute, sameAgent, screenKey, useAddress, useLeaving, agentHref } from "./router";
import type { Route } from "./router";
import { Bar, IconLink, LayoutContext, MuxviewMark, Screen, useMedia } from "../ui/kit";
import type { Layout } from "../ui/kit";
import { scrollPage } from "../ui/bar-follow";
import { Sheet, Toaster } from "../ui/overlays";
import { ComposeIcon } from "../ui/icons";
import { HostList, HostsScreen, Placeholder, SignIn } from "../screens/hosts";
import { AgentHomeScreen, AgentSidebar, ProjectScreen, useAgentInfo, useSideTop } from "../screens/agent";
import { SetupPageScreen } from "../screens/setup";
import { NewSessionScreen } from "../screens/start";
import { ConversationScreen } from "../screens/conversation";
import { OpenOverview, OpenTabs, useOpen, useOpenKeys, useOpenLooks } from "../screens/open";

const SIDEBAR_KEY = "muxview.sidebar";

function sidebarWanted(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_KEY) !== "hidden";
  } catch {
    return true;
  }
}

export function App({ signedIn: initiallySignedIn }: { signedIn: boolean }) {
  const [signedIn, setSignedIn] = useState(initiallySignedIn);
  useEffect(() => onSignedOut(() => setSignedIn(false)), []);
  // Drafts are the server's once signed in, so another browser finds them; read again on coming back to the page.
  useEffect(() => {
    if (!signedIn) {
      void connectDrafts(null);
      return;
    }
    void connectDrafts({
      all: () => api<{ drafts: Record<string, { text: string; at: number }> }>("GET", "/api/drafts").then((answer) => answer.drafts),
      put: (host, kind, session, text) => api<{ at: number }>("PUT", path("drafts", host, kind, session), { text }).then((answer) => answer.at),
    });
    const again = () => {
      if (!document.hidden) void readDrafts();
    };
    document.addEventListener("visibilitychange", again);
    window.addEventListener("focus", again);
    return () => {
      document.removeEventListener("visibilitychange", again);
      window.removeEventListener("focus", again);
    };
  }, [signedIn]);
  const address = useAddress();
  const route = useMemo(() => parseRoute(address), [address]);
  const wide = useMedia("(min-width: 1024px)");
  const [wanted, setWanted] = useState(sidebarWanted);
  const sidebar = wide && wanted;

  const toggleSidebar = useCallback(() => {
    setWanted((now) => {
      try {
        localStorage.setItem(SIDEBAR_KEY, now ? "hidden" : "shown");
      } catch {
        // Not kept: the next visit shows it again.
      }
      return !now;
    });
  }, []);
  // Put away, the sidebar slides out before it goes (motion.css).
  const [sideKept, setSideKept] = useState(sidebar);
  useEffect(() => {
    if (sidebar) {
      setSideKept(true);
      return;
    }
    const timer = window.setTimeout(() => setSideKept(false), 360);
    return () => window.clearTimeout(timer);
  }, [sidebar]);

  // Everything open, over the page; its tabs over a wide window's.
  const several = useOpen().length > 1;
  const [allShown, setAllShown] = useState(false);
  const showAll = useCallback(() => setAllShown(true), []);
  const hideAll = useCallback(() => setAllShown(false), []);
  useOpenKeys(route, showAll);
  useOpenLooks(route);

  const layout = useMemo<Layout>(
    () => ({
      wide,
      sidebar,
      toggleSidebar,
      inSidebar: (href: string) => {
        const target = parseRoute(href);
        return isHome(target) && sameAgent(target, route);
      },
      showAll,
      tabs: wide && several ? <OpenTabs route={route} /> : null,
    }),
    [wide, sidebar, toggleSidebar, route, showAll, several],
  );

  // A message about the screen before goes with it.
  const key = mainKey(route);
  useEffect(() => clearToasts(), [key]);

  if (!signedIn) {
    return (
      <I18nProvider locale={document.documentElement.lang || "en"}>
        <SignIn onSignedIn={() => setSignedIn(true)} />
        <Toaster />
      </I18nProvider>
    );
  }

  return (
    <I18nProvider locale={document.documentElement.lang || "en"}>
      <LayoutContext.Provider value={layout}>
        <div className={["app", wide ? "is-wide" : "", sidebar ? "with-sidebar" : ""].filter(Boolean).join(" ")}>
          {sidebar || sideKept ? (
            <aside className="sidebar" inert={!sidebar} key={route.page === "hosts" ? "side:hosts" : `side:${route.host}/${route.kind}`}>
              {route.page === "hosts" ? <HostsSidebar /> : <AgentSidebar route={route} />}
            </aside>
          ) : null}
          <div className="main">
            <Main key={key} route={route} sidebar={sidebar} />
          </div>
          <Toaster />
        </div>
        <OpenOverview route={route} open={allShown} onClose={hideAll} />
        <LeaveGuard />
      </LayoutContext.Provider>
    </I18nProvider>
  );
}

const mainKey = screenKey;

/** Where each list was, so Back lands on the same rows. */
const positions = new Map<string, number>();

function Main({ route, sidebar }: { route: Route; sidebar: boolean }) {
  const key = mainKey(route);
  const conversation = route.page === "conversation";
  useLayoutEffect(() => {
    if (conversation) return;
    const saved = positions.get(key);
    // The page's own scroll: its bar stays in sight.
    if (lastMove() === "pop" && saved !== undefined) {
      scrollPage(saved);
      // A list drawn from what was read before has its height now; one still reading gets there next frame.
      requestAnimationFrame(() => scrollPage(saved));
    } else {
      scrollPage(0);
    }
  }, [key, conversation]);
  useEffect(() => {
    let frame = 0;
    const onScroll = (): void => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => positions.set(key, window.scrollY));
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      cancelAnimationFrame(frame);
    };
  }, [key]);

  switch (route.page) {
    case "hosts":
      return sidebar ? <WideHome /> : <HostsScreen />;
    case "sessions":
    case "projects":
      return sidebar ? <AgentWide route={route} /> : <AgentHomeScreen route={route} />;
    case "setup":
      if (route.setup.name === "tab") return sidebar ? <AgentWide route={route} /> : <AgentHomeScreen route={route} />;
      return <SetupPageScreen route={route} />;
    case "project":
      return <ProjectScreen route={route} />;
    case "new":
      return <NewSessionScreen route={route} />;
    case "conversation":
      return <ConversationScreen route={route} />;
  }
}

function HostsSidebar() {
  const [pane, top] = useSideTop();
  return (
    <div className="side-pane" ref={pane}>
      <div className="side-top" ref={top}>
        <div className="side-head">
          <span className="icon-btn-space" />
          <div className="side-agent">
            <MuxviewMark size={26} />
            <div className="side-agent-text">
              <div className="side-agent-name">Muxview</div>
            </div>
          </div>
          <span className="icon-btn-space" />
        </div>
      </div>
      <div className="side-body">
        <HostList compact />
      </div>
    </div>
  );
}

/** A wide window with the hosts in the sidebar and nothing picked yet. */
function WideHome() {
  useEffect(() => {
    document.title = "Muxview";
  }, []);
  return (
    <Screen bar={<Bar title="" />} className="placeholder-screen">
      <Placeholder title="Muxview" />
    </Screen>
  );
}

/** An agent's home is in the sidebar: beside it, the agent and a way to start a session. */
function AgentWide({ route }: { route: Extract<Route, { page: "sessions" | "projects" | "setup" }> }) {
  const [info] = useAgentInfo(route.host, route.kind);
  useEffect(() => {
    document.title = `${info.name} · Muxview`;
  }, [info.name]);
  return (
    <Screen bar={<Bar title="" />} className="placeholder-screen">
      <Placeholder
        kind={route.kind}
        title={info.name}
        action={
          info.canStart ? (
            <IconLink label={t("agent_new_session")} href={`${agentHref(route.host, route.kind)}/new`} className="placeholder-action">
              <ComposeIcon />
              <span className="placeholder-action-label">{t("agent_new_session")}</span>
            </IconLink>
          ) : null
        }
      />
    </Screen>
  );
}

/** A page with changes not saved yet asks before it goes. */
function LeaveGuard() {
  const leaving = useLeaving();
  return (
    <Sheet
      open={leaving !== null}
      title={t("agent_web_discard_changes")}
      onDismiss={keepEditing}
      actions={[
        { label: t("agent_cancel"), act: keepEditing },
        { label: t("agent_discard"), danger: true, act: discardAndLeave },
      ]}
    />
  );
}
