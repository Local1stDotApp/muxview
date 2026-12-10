// Muxview's web page: the strings first, then sign-in or the page for the address.

import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/app.css";
import "./styles/motion.css";
import { createRoot } from "react-dom/client";
import { api } from "./core/api";
import { loadStrings } from "./core/l10n";
import { startRouting } from "./app/router";
import { App } from "./app/App";

async function boot(): Promise<void> {
  await loadStrings();
  let signedIn = false;
  try {
    signedIn = (await api<{ signedIn: boolean }>("GET", "/api/me")).signedIn;
  } catch {
    // Unreachable or signed out: sign-in shows, and says why when it is tried.
  }
  startRouting();
  createRoot(document.getElementById("app")!).render(<App signedIn={signedIn} />);
}

void boot();
