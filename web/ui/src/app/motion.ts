// How one page gives way to the next: on a phone the new page slides in over
// the one before and Back slides it away again, as in the apps; on a wide
// window the main pane fades across with a short shift. The browser's own
// swipe back has animated already, so that one changes at once, and so does
// every change for a reader who asked for less motion.

import { flushSync } from "react-dom";

export type Move = "push" | "pop" | "replace";

/** When the browser last animated a history move itself (Safari's edge swipe); the address change follows at once. */
let browserAnimatedAt = -Infinity;

window.addEventListener(
  "popstate",
  (event) => {
    if ((event as PopStateEvent & { hasUAVisualTransition?: boolean }).hasUAVisualTransition) browserAnimatedAt = performance.now();
  },
  true,
);

const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
const wide = window.matchMedia("(min-width: 1024px)");
let running: ViewTransition | null = null;

/**
 * Draws [update] as a move between pages: [changesPage] says whether the
 * main page is another one (a tab of the same page just changes).
 */
export function movePage(move: Move, changesPage: boolean, update: () => void): void {
  const byBrowser = performance.now() - browserAnimatedAt < 1000;
  browserAnimatedAt = -Infinity;
  const html = document.documentElement;
  if (!changesPage || byBrowser || reduced.matches || document.hidden || typeof document.startViewTransition !== "function") {
    // A move meanwhile ends the one under way where it stands.
    running?.skipTransition();
    update();
    return;
  }
  html.dataset.move = move === "replace" ? "fade" : move === "pop" ? "back" : "forward";
  html.dataset.moveStyle = wide.matches ? "pane" : "slide";
  // A bar in sight stays in place while its words cross-fade; one that went away with its page goes with it.
  if ((document.querySelector(".screen .bar")?.getBoundingClientRect().bottom ?? 0) > 0) html.dataset.moveBar = "";
  else delete html.dataset.moveBar;
  const transition = document.startViewTransition(() => flushSync(update));
  running = transition;
  void transition.finished.finally(() => {
    if (running !== transition) return;
    running = null;
    delete html.dataset.move;
    delete html.dataset.moveStyle;
    delete html.dataset.moveBar;
  });
}
