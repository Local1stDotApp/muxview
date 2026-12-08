// Sign-in, and the hosts with their agents: the first page on a phone, the
// sidebar's first page on a wide window.

import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { api, path } from "../core/api";
import type { Host, HostAgents } from "../core/api";
import { ltr, t, tn } from "../core/l10n";
import { message } from "../core/toast";
import { agentHref } from "../app/router";
import { useResource } from "../app/resource";
import { AgentMark, Bar, Button, Empty, InlineLoading, Loading, MuxviewMark, Problem, Screen, Section } from "../ui/kit";
import { ChevronIcon } from "../ui/icons";

// ---- Sign-in ----

export function SignIn({ onSignedIn }: { onSignedIn: () => void }) {
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    document.title = "Muxview";
    field.current?.focus();
  }, []);
  return (
    <main className="signin">
      <form
        className="signin-card"
        onSubmit={(event) => {
          event.preventDefault();
          if (busy) return;
          setBusy(true);
          setError(null);
          api("POST", "/api/login", { token })
            .then(() => onSignedIn())
            .catch((failure) => {
              setError(message(failure));
              setBusy(false);
              field.current?.select();
            });
        }}
      >
        <MuxviewMark size={64} />
        <h1 className="signin-title">Muxview</h1>
        <p className="signin-hint">{t("agent_web_token_hint")}</p>
        <input
          ref={field}
          className={error ? "field invalid" : "field"}
          type="password"
          autoComplete="current-password"
          placeholder={t("agent_web_token")}
          aria-label={t("agent_web_token")}
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? "signin-error" : undefined}
          dir="auto"
          value={token}
          onChange={(event) => {
            setToken(event.target.value);
            setError(null);
          }}
        />
        {error ? (
          <p className="field-problem" id="signin-error" role="alert">
            {error}
          </p>
        ) : null}
        <Button type="submit" variant="primary" size="lg" busy={busy} disabled={!token.trim()} className="signin-button">
          {t("agent_web_sign_in")}
        </Button>
      </form>
    </main>
  );
}

// ---- Hosts ----

const herdrWords: Record<string, string> = {
  running: "agent_web_herdr_running",
  stopped: "agent_web_herdr_stopped",
  missing: "agent_web_herdr_missing",
  unreachable: "agent_web_herdr_unknown",
  off: "agent_web_history_only",
};

export const herdrWord = (herdr: string): string => (herdrWords[herdr] ? t(herdrWords[herdr]) : herdr);

export function useHosts() {
  return useResource("hosts", () => api<{ hosts: Host[] }>("GET", "/api/hosts").then((answer) => answer.hosts));
}

export function useHostAgents(hostId: string) {
  return useResource(`agents:${hostId}`, () => api<HostAgents>("GET", path("hosts", hostId, "agents")));
}

/** The hosts as a page of their own: the first page on a phone. */
export function HostsScreen() {
  useEffect(() => {
    document.title = "Muxview";
  }, []);
  return (
    <Screen bar={<Bar title="Muxview" />} className="hosts-screen">
      <div className="page-column">
        <HostList />
      </div>
    </Screen>
  );
}

export function HostList({ compact = false, current }: { compact?: boolean; current?: { host: string; kind: string } }) {
  const hosts = useHosts();
  if (hosts.loading) return compact ? <InlineLoading label={t("agent_web_loading_hosts")} /> : <Loading label={t("agent_web_loading_hosts")} />;
  if (!hosts.data) return <Problem error={hosts.error} retry={hosts.reload} />;
  if (hosts.data.length === 0) return <Empty>{t("agent_web_no_hosts")}</Empty>;
  return (
    <div className={compact ? "host-list compact" : "host-list"}>
      {hosts.data.map((host) => (
        <HostSection key={host.id} host={host} compact={compact} current={current} />
      ))}
    </div>
  );
}

function HostSection({ host, compact, current }: { host: Host; compact: boolean; current?: { host: string; kind: string } }) {
  const agents = useHostAgents(host.id);
  const found = agents.data;
  const title = (
    <span className="host-title">
      <span className="host-name">{host.name}</span>
      {found ? <span className={`host-status herdr-${found.herdr}`}>{herdrWord(found.herdr)}</span> : null}
    </span>
  );
  let body;
  if (!found && agents.loading) body = <InlineLoading label={t("agent_web_agents_looking", host.name)} />;
  else if (!found) {
    body = (
      <div className="row row-static row-problem">
        <span className="row-text">
          <span className="row-detail bad">{message(agents.error)}</span>
        </span>
        <Button size="sm" variant="tinted" onClick={agents.reload}>
          {t("agent_web_try_again")}
        </Button>
      </div>
    );
  } else if (found.homes.length === 0) body = <div className="row row-static row-empty">{t("agent_web_no_agent_folders")}</div>;
  else {
    body = found.homes.map((home) => {
      const running = found.agents.filter((agent) => agent.kind === home.kind).length;
      const selected = current?.host === host.id && current.kind === home.kind;
      return (
        <a key={home.kind} className="row row-link agent-row" href={agentHref(host.id, home.kind)} aria-current={selected ? "page" : undefined}>
          <span className="row-leading">
            <AgentMark kind={home.kind} size={compact ? 30 : 36} />
          </span>
          <span className="row-text">
            <span className="row-title">{home.name}</span>
            <span className="row-detail mono-path" title={home.path}>
              {ltr(home.path)}
            </span>
          </span>
          <span className="row-value">
            {running > 0 ? <span className="badge badge-live">{tn("agent_web_running_count", running)}</span> : null}
            {home.installed ? null : <span className="badge">{t("agent_web_not_on_path")}</span>}
          </span>
          <span className="row-chevron" aria-hidden="true">
            <ChevronIcon />
          </span>
        </a>
      );
    });
  }
  return (
    <Section title={title} className="host-group">
      {body}
    </Section>
  );
}

/** A wide window with nothing picked in the sidebar. */
export function Placeholder({ kind, title, action }: { kind?: string; title: string; action?: ReactNode }) {
  return (
    <div className="placeholder">
      {kind ? <AgentMark kind={kind} size={72} /> : <MuxviewMark size={72} />}
      <div className="placeholder-title">{title}</div>
      {action}
    </div>
  );
}
