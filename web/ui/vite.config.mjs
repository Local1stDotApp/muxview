// Builds the page into dist/, which the server's build puts in its jar: the
// bundle, its stylesheet, and the strings it shares with the apps
// (spec/l10n/strings.json) as one file per language in dist/l10n/.
//
// The server sends `style-src 'self'; script-src 'self'`: no inline script
// or style may reach the page. Two React Aria hooks put a <style> element in
// the page at run time, which that policy refuses; `cspSafe` takes those two
// out at build time (their rules are in src/styles/base.css instead), and
// `cspCheck` fails the build if any runtime style or inline code is left.
// React DOM's own <style> is made only for `<style precedence>`, which the
// page never renders.

import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const stringsFile = fileURLToPath(new URL("../../spec/l10n/strings.json", import.meta.url));

/** strings.json as one table per language, English where a language lacks a key. */
function tables() {
  const shared = JSON.parse(readFileSync(stringsFile, "utf8"));
  const out = new Map();
  for (const locale of shared.locales) {
    const strings = {};
    for (const [key, texts] of Object.entries(shared.strings)) strings[key] = texts[locale] ?? texts.en;
    const plurals = {};
    for (const [key, forms] of Object.entries(shared.plurals)) {
      plurals[key] = Object.fromEntries(Object.entries(forms).map(([quantity, texts]) => [quantity, texts[locale] ?? texts.en]));
    }
    out.set(locale, JSON.stringify({ strings, plurals }));
  }
  return out;
}

/** dist/l10n/{locale}.json, and the same files from the dev server. */
function strings() {
  return {
    name: "muxview-strings",
    configureServer(server) {
      server.watcher.add(stringsFile);
      server.middlewares.use((request, response, next) => {
        const match = /^\/l10n\/([A-Za-z-]+)\.json$/.exec((request.url ?? "").split("?")[0]);
        if (!match) return next();
        const table = tables().get(match[1]);
        if (!table) {
          response.statusCode = 404;
          return response.end();
        }
        response.setHeader("Content-Type", "application/json");
        response.end(table);
      });
    },
    generateBundle() {
      for (const [locale, json] of tables()) this.emitFile({ type: "asset", fileName: `l10n/${locale}.json`, source: json });
    },
  };
}

/**
 * React Aria's usePress puts `[data-react-aria-pressable] {touch-action: …}`
 * in the page's head, and usePreventScroll `* {overscroll-behavior:
 * contain}` while an overlay is open, each in a <style> element made at run
 * time. The element is made but never added: base.css carries both rules.
 * A React Aria update that changes those lines stops the build here, so the
 * page can't ship with a style the policy refuses.
 */
const STYLE_SITES = [
  { file: /\/react-aria\/dist\/private\/interactions\/usePress\.m?js$/, line: "ownerDocument.head.prepend(style);" },
  { file: /\/react-aria\/dist\/private\/overlays\/usePreventScroll\.m?js$/, line: "document.head.prepend(style);" },
];

function cspSafe() {
  return {
    name: "muxview-csp-safe",
    enforce: "pre",
    transform(code, id) {
      const file = id.split("?")[0].replace(/\\/g, "/");
      const site = STYLE_SITES.find((candidate) => candidate.file.test(file));
      if (!site) return null;
      if (!code.includes(site.line) || !code.includes("createElement('style')")) {
        this.error(`${file}: React Aria no longer adds its <style> as this build expects; look at it again (vite.config.mjs, cspSafe)`);
      }
      return {
        code: code
          .split(site.line)
          .join("/* Muxview: the page's policy refuses a <style> made at run time; base.css has this rule. */")
          .split("createElement('style')")
          .join("createElement('template')"),
        map: null,
      };
    },
  };
}

/** What the server's policy would refuse, looked for in what was built. */
const REFUSED_CODE = [
  [/createElement\(\s*["'`]style["'`]\s*\)/g, "a <style> element made at run time"],
  [/\.insertRule\(/g, "a CSS rule added at run time"],
  [/adoptedStyleSheets/g, "a stylesheet adopted at run time"],
  [/new CSSStyleSheet\(/g, "a stylesheet made at run time"],
  [/setAttribute\(\s*["'`]style["'`]/g, "a style attribute"],
  [/\beval\(|new Function\(/g, "code made from text"],
];

/**
 * React DOM makes a <style> only for a component that renders
 * `<style href precedence>`, which it hoists into the head; the page renders
 * no <style> element (checked in buildStart), so that code never runs.
 */
const reactHoistedStyle = (code, at) => code.slice(Math.max(0, at - 240), at).includes("data-precedence");

function cspCheck() {
  const sources = fileURLToPath(new URL("src", import.meta.url));
  return {
    name: "muxview-csp-check",
    apply: "build",
    enforce: "post",
    buildStart() {
      for (const file of readdirSync(sources, { recursive: true })) {
        if (!/\.[jt]sx$/.test(String(file))) continue;
        if (/<style[\s>]/.test(readFileSync(`${sources}/${file}`, "utf8"))) this.error(`src/${file}: a <style> element, which the page's policy refuses`);
      }
    },
    generateBundle(_, bundle) {
      const problems = [];
      for (const file of Object.values(bundle)) {
        if (file.type === "chunk") {
          for (const [pattern, what] of REFUSED_CODE) {
            for (const found of file.code.matchAll(pattern)) {
              if (what.startsWith("a <style>") && reactHoistedStyle(file.code, found.index)) continue;
              problems.push(`${file.fileName}: ${what}, at …${file.code.slice(Math.max(0, found.index - 120), found.index + 60)}…`);
            }
          }
        } else if (file.fileName.endsWith(".html")) {
          const html = String(file.source);
          if (/<script(?![^>]*\bsrc=)[^>]*>/i.test(html)) problems.push(`${file.fileName}: an inline <script>`);
          if (/<style[\s>]/i.test(html)) problems.push(`${file.fileName}: an inline <style>`);
          if (/\sstyle\s*=/i.test(html)) problems.push(`${file.fileName}: a style attribute`);
          if (/\s(?:src|href)\s*=\s*["']?(?:https?:)?\/\//i.test(html)) problems.push(`${file.fileName}: something loaded from elsewhere`);
          if (/\son[a-z]+\s*=/i.test(html)) problems.push(`${file.fileName}: an inline event handler`);
        }
      }
      if (problems.length > 0) this.error(`The page's Content-Security-Policy would refuse:\n  ${problems.join("\n  ")}`);
    },
  };
}

export default defineConfig({
  base: "./",
  plugins: [cspSafe(), react(), strings(), cspCheck()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
    // Nothing inlined as a data: address; the polyfill would add code to the page for browsers it doesn't support.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    chunkSizeWarningLimit: 900,
  },
  server: {
    host: "127.0.0.1",
    port: 5190,
    strictPort: true,
    // `npm run dev` against a server on this computer: MUXVIEW_DEV_SERVER=http://127.0.0.1:8150
    proxy: { "/api": { target: process.env.MUXVIEW_DEV_SERVER ?? "http://127.0.0.1:8080", changeOrigin: false } },
  },
});
