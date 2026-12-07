// Muxview's web page: picks the screen for the address, after sign-in.

import { api, onSignedOut } from "./api";
import { clear } from "./dom";
import { loadStrings } from "./l10n";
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
  const parts = location.hash.replace(/^#\/?/, "").split("/").filter(Boolean).map(decodeURIComponent);
  document.title = "Muxview";
  if (parts[0] === "h" && parts.length === 3) show(sessionsView(parts[1], parts[2]));
  else if (parts[0] === "h" && parts.length === 4 && parts[3] === "new") show(newSessionView(parts[1], parts[2]));
  else if (parts[0] === "h" && parts.length >= 4) show(conversationView(parts[1], parts[2], parts[3]));
  else show(hostsView());
}

function signIn(): void {
  show(signInView(route));
}

onSignedOut(signIn);
window.addEventListener("hashchange", route);
void loadStrings()
  .then(() => api<{ signedIn: boolean }>("GET", "/api/me"))
  .then((me) => (me.signedIn ? route() : signIn()))
  .catch(() => signIn());
