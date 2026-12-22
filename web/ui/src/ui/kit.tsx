// The page's building blocks: bars, buttons that spin while their call is
// on its way, rows, states that fill a page, and the agents' marks.

import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { AnchorHTMLAttributes, ButtonHTMLAttributes, CSSProperties, ReactNode, Ref } from "react";
import { t } from "../core/l10n";
import { back, cameFrom } from "../core/nav";
import { markOf } from "../core/marks";
import { message, toast } from "../core/toast";
import { BackIcon, ChevronIcon, SidebarIcon } from "./icons";
import { BarFollower } from "./bar-follow";

// ---- Where a screen shows ----

export interface Layout {
  /** A window wide enough for the sidebar. */
  wide: boolean;
  /** The sidebar shows beside the page. */
  sidebar: boolean;
  toggleSidebar(): void;
  /** Back links to these show nothing while the sidebar shows them. */
  inSidebar(href: string): boolean;
  /** Everything open, at a glance. */
  showAll(): void;
  /** Over a wide window's page, once more than one session is open. */
  tabs: ReactNode;
}

export const LayoutContext = createContext<Layout>({ wide: false, sidebar: false, toggleSidebar() {}, inSidebar: () => false, showAll() {}, tabs: null });
export const useLayout = (): Layout => useContext(LayoutContext);

export function useMedia(query: string): boolean {
  const [matches, setMatches] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const list = window.matchMedia(query);
    const changed = (): void => setMatches(list.matches);
    changed();
    list.addEventListener("change", changed);
    return () => list.removeEventListener("change", changed);
  }, [query]);
  return matches;
}

// ---- Busy taps ----

/**
 * A tap's network work: the control spins at once, other controls stay
 * free, and a failure ends with its reason. A second tap while it runs does
 * nothing.
 */
export function useBusy(): [boolean, (work: () => Promise<unknown>) => void] {
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const run = useCallback((work: () => Promise<unknown>) => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    void work()
      .catch((error) => toast(message(error)))
      .finally(() => {
        running.current = false;
        if (mounted.current) setBusy(false);
      });
  }, []);
  return [busy, run];
}

// ---- Controls ----

export function Spinner({ size = 18, className }: { size?: number; className?: string }) {
  return <span className={className ? `spinner ${className}` : "spinner"} style={{ "--spinner": `${size}px` } as CSSProperties} aria-hidden="true" />;
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  busy?: boolean;
  variant?: "primary" | "plain" | "tinted" | "ghost";
  size?: "sm" | "md" | "lg";
  ref?: Ref<HTMLButtonElement>;
};

/** A button with words; [busy] puts a spinner in its place, keeping its size. */
export function Button({ busy = false, variant = "plain", size = "md", className, children, disabled, ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      className={["btn", `btn-${variant}`, `btn-${size}`, busy ? "is-busy" : "", className ?? ""].filter(Boolean).join(" ")}
      aria-busy={busy || undefined}
      disabled={disabled}
      {...rest}
    >
      <span className="btn-label">{children}</span>
      {busy ? <Spinner size={size === "sm" ? 14 : 16} className="btn-spinner" /> : null}
    </button>
  );
}

type IconButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { label: string; busy?: boolean; variant?: "plain" | "glass"; ref?: Ref<HTMLButtonElement> };

/** A round 44-point button with an icon, named by [label]. */
export function IconButton({ label, busy = false, variant = "plain", className, children, ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      className={["icon-btn", `icon-btn-${variant}`, busy ? "is-busy" : "", className ?? ""].filter(Boolean).join(" ")}
      aria-label={label}
      title={label}
      aria-busy={busy || undefined}
      {...rest}
    >
      {busy ? <Spinner size={18} /> : children}
    </button>
  );
}

/** A link that looks like an icon button. */
export function IconLink({ label, className, children, ...rest }: AnchorHTMLAttributes<HTMLAnchorElement> & { label: string }) {
  return (
    <a className={["icon-btn", "icon-btn-plain", className ?? ""].filter(Boolean).join(" ")} aria-label={label} title={label} {...rest}>
      {children}
    </a>
  );
}

/**
 * Back: the browser's Back when the page came from there, so the history
 * doesn't grow a copy of it. While the sidebar shows where it goes, there
 * is no Back.
 */
export function BackButton({ href, label }: { href: string; label?: string }) {
  const layout = useLayout();
  if (layout.sidebar && layout.inSidebar(href)) return null;
  return (
    <a
      className="icon-btn icon-btn-plain back-btn"
      href={href}
      aria-label={label ?? t("agent_back")}
      title={label ?? t("agent_back")}
      onClick={(event) => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0 || !cameFrom(href)) return;
        event.preventDefault();
        back();
      }}
    >
      <BackIcon />
    </a>
  );
}

/** The wide window's sidebar, shown or put away. */
export function SidebarToggle() {
  const layout = useLayout();
  if (!layout.wide) return null;
  return (
    <IconButton label={t("agent_sessions")} aria-expanded={layout.sidebar} onClick={layout.toggleSidebar} className="sidebar-toggle">
      <SidebarIcon />
    </IconButton>
  );
}

// ---- Bars ----

/**
 * A page's bar: Back and the page's actions at the ends, the title in the
 * middle of the window however wide each end is (both ends take the width
 * of the wider one), truncated. Each part floats over the page as glass of
 * its own, and the page shows between them (see bar-follow.ts).
 */
export function Bar({ start, title, subtitle, under, end, className }: { start?: ReactNode; title: ReactNode; subtitle?: ReactNode; under?: ReactNode; end?: ReactNode; className?: string }) {
  const startRef = useRef<HTMLDivElement>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const rowRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const measure = (): void => {
      const side = Math.max(startRef.current?.offsetWidth ?? 0, endRef.current?.offsetWidth ?? 0, 44);
      rowRef.current?.style.setProperty("--bar-side", `${side}px`);
    };
    measure();
    const observer = new ResizeObserver(measure);
    if (startRef.current) observer.observe(startRef.current);
    if (endRef.current) observer.observe(endRef.current);
    return () => observer.disconnect();
  }, []);
  const { tabs } = useLayout();
  const titled = (title !== "" && title !== null && title !== undefined) || Boolean(subtitle);
  return (
    <header className={className ? `bar ${className}` : "bar"}>
      {tabs}
      <div className="bar-row" ref={rowRef}>
        <div className="bar-side bar-start">
          <div className="bar-side-inner" ref={startRef}>
            <SidebarToggle />
            {start}
          </div>
        </div>
        {titled ? (
          <div className="bar-titles">
            {typeof title === "string" ? (
              <h1 className="bar-title" dir="auto">
                {title}
              </h1>
            ) : (
              title
            )}
            {subtitle ? <div className="bar-subtitle">{subtitle}</div> : null}
            {under}
          </div>
        ) : (
          <div />
        )}
        <div className="bar-side bar-end">
          <div className="bar-side-inner" ref={endRef}>
            {end}
          </div>
        </div>
      </div>
    </header>
  );
}

/**
 * A page under its bar: the page starts under the bar, however tall the bar
 * is, and runs under it as it scrolls. The bar goes away with the page and
 * comes back as the reader scrolls up (see bar-follow.ts).
 */
export function Screen({ bar, children, className, after }: { bar: ReactNode; children: ReactNode; className?: string; after?: ReactNode }) {
  const screenRef = useRef<HTMLDivElement>(null);
  const spanRef = useRef<HTMLDivElement>(null);
  const layerRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const screen = screenRef.current;
    const span = spanRef.current;
    const layer = layerRef.current;
    if (!screen || !span || !layer) return;
    let height = -1;
    let width = -1;
    const measure = (): void => {
      const nowHeight = (layer.firstElementChild as HTMLElement | null)?.offsetHeight ?? 0;
      const nowWidth = span.offsetWidth;
      if (nowHeight !== height) screen.style.setProperty("--bar-height", `${nowHeight}px`);
      // The bar spans the screen from a layer with no width. The span has no height, so the bar's height, which moves the page, never measures it again.
      if (nowWidth !== width) screen.style.setProperty("--screen-w", `${nowWidth}px`);
      height = nowHeight;
      width = nowWidth;
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(span);
    if (layer.firstElementChild) observer.observe(layer.firstElementChild);
    const follower = new BarFollower(layer);
    follower.start();
    return () => {
      observer.disconnect();
      follower.stop();
    };
  }, []);
  return (
    <div className={className ? `screen ${className}` : "screen"} ref={screenRef}>
      <div className="screen-span" ref={spanRef} />
      <div className="bar-layer" ref={layerRef}>
        {bar}
      </div>
      <main className="screen-body">{children}</main>
      {after}
    </div>
  );
}

// ---- States ----

/** Whether a page is sliding in or across now (motion.ts marks the page while it moves). */
const pageMoving = (): boolean => document.documentElement.dataset.move !== undefined;

/**
 * [element] came in place of a spinner: it fades in, unless the page is
 * still sliding in, which brings it along (a fade then waited for the slide
 * to end in Chrome, and the page came in empty).
 */
export function arrive(element: HTMLElement): void {
  if (pageMoving()) return;
  element.classList.add("arrived");
  // Off once it has faded in: a fade that started late (a long first layout)
  // was cut off at a fixed time, and the rows popped in.
  const done = (event?: AnimationEvent): void => {
    if (event && (event.target !== element || event.animationName !== "arrive")) return;
    element.classList.remove("arrived");
    element.removeEventListener("animationend", done);
    element.removeEventListener("animationcancel", done);
    window.clearTimeout(timer);
  };
  element.addEventListener("animationend", done);
  element.addEventListener("animationcancel", done);
  // Never left on, should it not run at all (a page hidden meanwhile).
  const timer = window.setTimeout(done, 3000);
}

/**
 * A page still reading: centred in the space under the bar. What it read
 * fades in in its place, and only that: what showed beside the spinner stays
 * as it is. The whole page once faded in again, so an agent's tabs went away
 * for a moment each time one of them had read.
 */
export function Loading({ label }: { label: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const place = ref.current?.parentElement;
    if (!place) return;
    return () => {
      // The spinner goes before what was read comes in: whatever has a height beside it now showed already.
      const showed = new Set([...place.children].filter((child) => child instanceof HTMLElement && child.offsetHeight > 0));
      queueMicrotask(() => {
        if (!place.isConnected) return;
        for (const child of place.children) if (!showed.has(child) && child instanceof HTMLElement) arrive(child);
      });
    };
  }, []);
  return (
    <div className="state" role="status" ref={ref}>
      <Spinner size={24} />
      <div className="state-text">{label}</div>
    </div>
  );
}

export function Empty({ children, icon }: { children: ReactNode; icon?: ReactNode }) {
  return (
    <div className="state">
      {icon}
      <div className="state-text">{children}</div>
    </div>
  );
}

/** What went wrong, with a way to ask again. */
export function Problem({ error, retry }: { error: unknown; retry?: () => void }) {
  return (
    <div className="state state-problem" role="alert">
      <div className="state-text">{message(error)}</div>
      {retry ? (
        <Button variant="tinted" onClick={retry}>
          {t("agent_web_try_again")}
        </Button>
      ) : null}
    </div>
  );
}

export function InlineLoading({ label }: { label: string }) {
  return (
    <div className="inline-loading" role="status">
      <Spinner size={16} />
      <span>{label}</span>
    </div>
  );
}

// ---- Rows ----

export function Section({ title, children, footer, className }: { title?: ReactNode; children: ReactNode; footer?: ReactNode; className?: string }) {
  return (
    <section className={className ? `group ${className}` : "group"}>
      {title ? <h2 className="group-title">{title}</h2> : null}
      <div className="group-rows">{children}</div>
      {footer ? <div className="group-footer">{footer}</div> : null}
    </section>
  );
}

export function SectionTitle({ children }: { children: ReactNode }) {
  return <h2 className="section-title">{children}</h2>;
}

export function Footnote({ children, bad = false }: { children: ReactNode; bad?: boolean }) {
  return <p className={bad ? "footnote bad" : "footnote"}>{children}</p>;
}

/** A row that opens another page, with its value at the end, as the apps' rows. */
export function NavRow({
  href,
  onClick,
  title,
  detail,
  value,
  leading,
  current = false,
  disclosure = true,
}: {
  href?: string;
  onClick?: () => void;
  title: ReactNode;
  detail?: ReactNode;
  value?: ReactNode;
  leading?: ReactNode;
  current?: boolean;
  disclosure?: boolean;
}) {
  const body = (
    <>
      {leading ? <span className="row-leading">{leading}</span> : null}
      <span className="row-text">
        <span className="row-title">{title}</span>
        {detail ? <span className="row-detail">{detail}</span> : null}
      </span>
      {value ? <span className="row-value">{value}</span> : null}
      {disclosure ? (
        <span className="row-chevron" aria-hidden="true">
          <ChevronIcon />
        </span>
      ) : null}
    </>
  );
  if (href !== undefined) {
    return (
      <a className="row row-link" href={href} aria-current={current ? "page" : undefined}>
        {body}
      </a>
    );
  }
  return (
    <button type="button" className="row row-link" onClick={onClick}>
      {body}
    </button>
  );
}

/**
 * Muxview's own mark: an M in square cells with a terminal's block cursor
 * after it, on a dark tile. The home-screen and tab icons are the same mark
 * (icons.py draws them); its cells are in the launcher icon's units.
 */
export function MuxviewMark({ size = 56 }: { size?: number }) {
  return (
    <svg className="muxview-mark" width={size} height={size} viewBox="0 0 64 64" aria-hidden="true" focusable="false">
      <rect className="muxview-mark-tile" x="2" y="2" width="60" height="60" rx="14" />
      <g transform="translate(32 32) scale(0.6667) translate(-54 -54)">
        <path className="muxview-mark-cells" d="M24 36.5h7v35h-7zM52 36.5h7v35h-7zM30 43.5h8v7h-8zM45 43.5h8v7h-8zM37 49.5h9v8h-9z" />
        <path className="muxview-mark-cursor" d="M66 36.5h18v35h-18z" />
      </g>
    </svg>
  );
}

// ---- Agents ----

/** An agent's mark, drawn from the characters its CLI prints for itself. */
export function AgentMark({ kind, size = 28 }: { kind: string; size?: number }) {
  const mark = markOf(kind);
  if (!mark) return <span className="agent-mark agent-mark-none" style={{ "--mark": `${size}px` } as CSSProperties} aria-hidden="true" />;
  if ("text" in mark) {
    return (
      <span className="agent-mark agent-mark-text" style={{ "--mark": `${size}px` } as CSSProperties} aria-hidden="true">
        {mark.text}
      </span>
    );
  }
  const art = mark.art;
  // In a square, centred, with the art's own proportions.
  return (
    <span className="agent-mark" style={{ "--mark": `${size}px` } as CSSProperties} aria-hidden="true">
      <svg viewBox={`0 0 ${art.width} ${art.height * art.aspect}`} shapeRendering="crispEdges" focusable="false">
        {art.runs.map((run, index) => (
          <rect key={index} x={run.x} y={run.y * art.aspect} width={run.length} height={art.aspect} fill={run.color || "currentColor"} />
        ))}
      </svg>
    </span>
  );
}

/** The words for an agent's state, as the apps word it on the lists and the session screen. */
export function statusWord(status: string | null | undefined): string {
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
export function LiveWord({ live, background }: { live: string | null; background?: number | null }) {
  if (!live) return null;
  const label = statusWord(live);
  const atRest = live === "idle" || live === "done";
  return (
    <span className={`live-word live-${live}`}>
      <span className="live-dot" aria-hidden="true" />
      {background && background > 0 && atRest ? t("agent_status_background", label, background) : label}
    </span>
  );
}
