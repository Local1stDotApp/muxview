// Muxview's web page: picks the screen for the address, after sign-in.

import { api, onSignedOut } from "./api";
import { clear } from "./dom";
import { loadStrings, t } from "./l10n";
import { routed, shownAddress, stay } from "./nav";
import { setupRoute } from "./setup";
import { projectsRoute } from "./projects";
import { newSessionView } from "./start";
import { conversationView, hostsView, sessionsView, signInView } from "./views";
import type { View } from "./views";

const root = document.getElementById("app")!;
let current: View | null = null;

function show(view: View): void {
  current?.close();
  current = view;
  // A message about the screen before goes with it.
  document.querySelectorAll(".toast").forEach((toast) => toast.remove());
  clear(root);
  root.appendChild(view.el);
  window.scrollTo(0, 0);
}

function route(): void {
  routed(location.hash);
  // After a "?", the words of a search (q) or of Find (find), the file a Setup page shows (path), or New session's folder (project).
  const [where, query = ""] = location.hash.replace(/^#\/?/, "").split("?");
  const parts = where.split("/").filter(Boolean).map(decodeURIComponent);
  const words = new URLSearchParams(query);
  document.title = "Muxview";
  const setup = parts[0] === "h" && parts[3] === "setup" ? setupRoute(parts[1], parts[2], parts.slice(4), words) : null;
  if (setup) show(setup);
  else if (parts[0] === "h" && parts.length === 3) show(sessionsView(parts[1], parts[2], words.get("q") ?? ""));
  else if (parts[0] === "h" && parts[3] === "projects") show(projectsRoute(parts[1], parts[2], parts[4] ?? null));
  else if (parts[0] === "h" && parts.length === 4 && parts[3] === "new") show(newSessionView(parts[1], parts[2], words.get("project")));
  else if (parts[0] === "h" && parts.length >= 4) show(conversationView(parts[1], parts[2], parts[3], words.get("find")));
  else show(hostsView());
}

function signIn(): void {
  show(signInView(route));
}

/** A page with changes not saved yet asks before it goes; called off, the address goes back to it. */
function moved(): void {
  // Back on the page shown, as after leaving was called off: it stays as it is.
  if (location.hash === shownAddress()) return;
  if (current?.unsaved?.() && !window.confirm(t("agent_web_discard_changes"))) {
    stay();
    return;
  }
  route();
}

onSignedOut(signIn);
window.addEventListener("hashchange", moved);
window.addEventListener("beforeunload", (event) => {
  if (!current?.unsaved?.()) return;
  event.preventDefault();
  event.returnValue = "";
});
void loadStrings()
  .then(() => api<{ signedIn: boolean }>("GET", "/api/me"))
  .then((me) => (me.signedIn ? route() : signIn()))
  .catch(() => signIn());
