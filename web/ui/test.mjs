// Runs the shared samples in spec/completion/cases.json against the page's
// completion code, as the Kotlin and Swift tests run them. `npm test`.
import { build } from "esbuild";
import { readdirSync, readFileSync } from "node:fs";
import { deepStrictEqual } from "node:assert";

const bundle = await build({ entryPoints: ["src/core/completion-text.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { token, apply } = await import("data:text/javascript," + encodeURIComponent(bundle.outputFiles[0].text));
const cases = JSON.parse(readFileSync(new URL("../../spec/completion/cases.json", import.meta.url), "utf8"));

const asToken = (value) => (value ? { kind: value[0], start: value[1], end: value[2], query: value[3] } : null);
let count = 0;
for (const sample of cases.tokens) {
  deepStrictEqual(token(sample.text, sample.cursor), asToken(sample.token), `${JSON.stringify(sample.text)} @ ${sample.cursor}`);
  count++;
}
for (const sample of cases.apply) {
  deepStrictEqual(apply(sample.text, asToken(sample.token), sample.insert), { text: sample.result, cursor: sample.cursor }, sample.text);
  count++;
}
// An emoji is two UTF-16 units, as the apps count them.
deepStrictEqual(token("😀 @sr", 6), { kind: "file", start: 3, end: 6, query: "sr" });
deepStrictEqual(apply("😀 @sr", { kind: "file", start: 3, end: 6, query: "sr" }, "@src/"), { text: "😀 @src/", cursor: 8 });
console.log(`completion: ${count + 2} samples pass`);

// An attachment's reference goes in with a space on each side, and the caret
// past the space after it, never touching the path.
const attach = await build({ entryPoints: ["src/core/attach-text.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { inserting } = await import("data:text/javascript," + encodeURIComponent(attach.outputFiles[0].text));
const insertions = [
  [["@/tmp/a.png", "look", 4], ["look @/tmp/a.png ", 17]],
  [["@/tmp/a.png", "", 0], ["@/tmp/a.png ", 12]],
  [["@/tmp/a.png", "see and tell", 3], ["see @/tmp/a.png and tell", 16]],
  [["@/tmp/a.png", "see  and", 4], ["see @/tmp/a.png and", 16]],
  [["@/tmp/a.png", "a\nb", 1], ["a @/tmp/a.png\nb", 14]],
  [["@/tmp/a.png", "seeXand", 3, 4], ["see @/tmp/a.png and", 16]],
];
for (const [args, expected] of insertions) deepStrictEqual(inserting(...args), expected, JSON.stringify(args));
console.log(`attachments: ${insertions.length} samples pass`);

// A draft stays per session, case aside; a blank one is dropped; past 40 the
// oldest go; a draft follows its conversation to a new id.
const draftsBundle = await build({ entryPoints: ["src/core/drafts.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const kept = new Map();
globalThis.localStorage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)) };
const { draft, setDraft, moveDraft, connectDrafts, readDrafts, onDraftsChanged } = await import("data:text/javascript," + encodeURIComponent(draftsBundle.outputFiles[0].text));
let draftChecks = 0;
const same = (actual, expected, what) => { deepStrictEqual(actual, expected, what); draftChecks++; };
setDraft("lab", "claude", "AB-12", "half a thought");
same(draft("lab", "claude", "ab-12"), "half a thought", "found again whatever the case");
same(draft("lab", "codex", "ab-12"), "", "another agent's session has its own");
setDraft("lab", "claude", "ab-12", "  \n ");
same(draft("lab", "claude", "ab-12"), "", "a blank box keeps nothing");
for (let i = 0; i < 41; i++) setDraft("lab", "codex", `s${i}`, `words ${i}`);
same(draft("lab", "codex", "s0"), "", "the oldest goes past 40");
same(draft("lab", "codex", "s1"), "words 1", "the rest stay");
same(draft("lab", "codex", "s40"), "words 40", "with the newest");
setDraft("lab", "codex", "s1", "words 1 again");
setDraft("lab", "codex", "s41", "words 41");
same(draft("lab", "codex", "s1"), "words 1 again", "one typed into again counts as new");
same(draft("lab", "codex", "s2"), "", "so the next oldest goes");
setDraft("lab", "grok", "agent:w1:p3", "before its id");
moveDraft("lab", "grok", "agent:w1:p3", "0c11-aa");
same([draft("lab", "grok", "agent:w1:p3"), draft("lab", "grok", "0c11-aa")], ["", "before its id"], "moves to the session's id");
// The server keeps them, so another browser finds them; what this browser holds and the server lacks goes to it.
const held = new Map();
let clock = 100;
const puts = [];
const fakeServer = {
  all: async () => Object.fromEntries([...held].map(([key, value]) => [key, value])),
  put: async (host, kind, session, text) => {
    const key = `${host}/${kind}/${session}`;
    puts.push(key);
    clock += 1;
    if (text.trim()) held.set(key, { text, at: clock }); else held.delete(key);
    return clock;
  },
};
const settle = () => new Promise((done) => setTimeout(done, 700));
held.set("lab/claude/far-1", { text: "typed in another browser", at: 50 });
let heard = 0;
const stopHearing = onDraftsChanged(() => heard++);
await connectDrafts(fakeServer);
await settle();
same(draft("lab", "claude", "far-1"), "typed in another browser", "another browser's draft shows here");
same(heard, 1, "and the page hears of it");
same(held.get("lab/grok/0c11-aa")?.text, "before its id", "one kept here before goes to the server");
setDraft("lab", "claude", "far-1", "typed here now");
held.set("lab/claude/far-1", { text: "typed there meanwhile", at: 60 });
await connectDrafts(fakeServer);
await settle();
same([draft("lab", "claude", "far-1"), held.get("lab/claude/far-1")?.text], ["typed here now", "typed here now"], "what was typed here and not sent wins");
held.set("lab/claude/far-1", { text: "edited there later", at: 500 });
await connectDrafts(fakeServer);
same(draft("lab", "claude", "far-1"), "edited there later", "a later edit there replaces one sent from here");
held.delete("lab/claude/far-1");
await connectDrafts(fakeServer);
same(draft("lab", "claude", "far-1"), "", "sent from another browser, it goes here too");
setDraft("lab", "claude", "near-2", "one");
setDraft("lab", "claude", "near-2", "one two");
await settle();
same([held.get("lab/claude/near-2")?.text, puts.filter((key) => key === "lab/claude/near-2").length], ["one two", 1], "sent once typing pauses");
setDraft("lab", "claude", "near-2", "");
await settle();
same(held.has("lab/claude/near-2"), false, "emptied here, the server's goes too");
let letThrough = () => {};
const slowServer = { ...fakeServer, put: (...args) => new Promise((done) => { letThrough = () => done(fakeServer.put(...args)); }) };
await connectDrafts(slowServer);
setDraft("lab", "claude", "race-3", "sent as it goes");
await settle();
setDraft("lab", "claude", "race-3", "");
await settle();
letThrough();
await settle();
letThrough();
await settle();
same([held.has("lab/claude/race-3"), draft("lab", "claude", "race-3")], [false, ""], "emptied while its text was on the way, the server's goes too");
await connectDrafts(null);
stopHearing();
console.log(`drafts: ${draftChecks} checks pass`);

// The page's language: the browser's first one that Muxview has, with that
// language's plural forms, the browser's own tag for dates, and the page's
// direction; a language that can't be read falls back to English. time.ts
// comes in the same bundle, so it sees the language l10n.ts loaded.
const l10nBundle = await build({
  stdin: { contents: 'export * from "./src/core/l10n"; export { relativeTime } from "./src/core/time";', resolveDir: ".", loader: "ts" },
  bundle: true, format: "esm", write: false, target: "es2022",
});
const shared = JSON.parse(readFileSync(new URL("../../spec/l10n/strings.json", import.meta.url), "utf8"));
const inLanguage = (texts, locale) => texts[locale] ?? texts.en;
const tableFor = (locale) => ({
  strings: Object.fromEntries(Object.entries(shared.strings).map(([key, texts]) => [key, inLanguage(texts, locale)])),
  plurals: Object.fromEntries(Object.entries(shared.plurals).map(([key, forms]) => [key, Object.fromEntries(Object.entries(forms).map(([form, texts]) => [form, inLanguage(texts, locale)]))])),
});
const unreadable = new Set();
globalThis.fetch = async (url) => {
  const locale = String(url).match(/^l10n\/(.+)\.json$/)[1];
  return unreadable.has(locale) ? { ok: false, status: 404 } : { ok: true, json: async () => tableFor(locale) };
};
globalThis.document = { documentElement: {} };
const l10n = await import("data:text/javascript," + encodeURIComponent(l10nBundle.outputFiles[0].text));
const page = document.documentElement;
let l10nChecks = 0;
const holds = (actual, expected, what) => { deepStrictEqual(actual, expected, what); l10nChecks++; };
for (const [wanted, locale] of [
  [["de-AT", "en"], "de"], [["sv", "nb", "fr-CA"], "fr"], [["sv"], "en"], [[], "en"], [["ar-EG"], "ar"],
  [["zh-TW"], "zh-Hant"], [["zh-HK"], "zh-Hant"], [["zh-Hant-CN"], "zh-Hant"], [["zh"], "zh-Hans"], [["zh-CN"], "zh-Hans"],
  [["pt-PT"], "pt-BR"], [["in-ID"], "id"],
]) holds(l10n.pickLocale(wanted), locale, JSON.stringify(wanted));
await l10n.loadStrings(["pl-PL"]);
holds([1, 2, 5, 12, 22].map((n) => l10n.tn("agent_web_files_at_a_time", n)),
  ["Najwyżej 1 plik naraz", "Najwyżej 2 pliki naraz", "Najwyżej 5 plików naraz", "Najwyżej 12 plików naraz", "Najwyżej 22 pliki naraz"], "Polish forms");
holds([page.lang, page.dir, l10n.dateLocale(), l10n.ltr("~/.claude")], ["pl", "ltr", "pl-PL", "~/.claude"], "a Polish page, dates as pl-PL");
await l10n.loadStrings(["ar"]);
holds([2, 15].map((n) => l10n.tn("agent_web_show_all_lines", n)), ["عرض السطرين", "عرض كل الأسطر (15)"], "Arabic forms");
holds([page.dir, l10n.rtl(), l10n.ltr("~/.claude")], ["rtl", true, "⁦~/.claude⁩"], "Arabic reads right to left, a path left to right");
await l10n.loadStrings(["de-CH"]);
holds(l10n.t("agent_web_cannot_start", "Codex"), "Codex kann hier nicht starten: Herdr muss auf dem Host installiert sein und der Befehl für Codex im PATH der SSH-Anmeldung liegen.", "one name in two places");
holds([l10n.t("agent_web_server_unreachable"), l10n.t("agent_web_server_answered", 502), l10n.t("agent_web_unknown_key")],
  ["Der Muxview-Server ist nicht erreichbar", "Der Server hat mit 502 geantwortet", "agent_web_unknown_key"], "{app}, %d, and a key without a string");
const minutesAgo = (minutes) => Date.now() / 1000 - minutes * 60;
holds([l10n.relativeTime(minutesAgo(5)), l10n.relativeTime(minutesAgo(5), true), l10n.relativeTime(minutesAgo(0))],
  ["Vor 5 Minuten", "vor 5 Minuten", "Jetzt"], "a time ago starts as a label does, and keeps its noun's capital inside a sentence");
unreadable.add("fr");
await l10n.loadStrings(["fr"]);
holds([page.lang, l10n.t("agent_web_try_again"), l10n.tn("agent_web_show_all_lines", 30)], ["en", "Try Again", "Show all 30 lines"], "French unreadable: English");
holds([l10n.relativeTime(minutesAgo(5)), l10n.relativeTime(minutesAgo(0))], ["5 minutes ago", "Now"], "English times ago");
console.log(`l10n: ${l10nChecks} checks pass`);

// A text field reads in the direction typed into it, whatever the page's:
// every <textarea> and every <input> that takes words names its direction.
// A switch, a file chooser or a hidden field keeps the page's.
let fields = 0;
const missing = [];
for (const file of readdirSync(new URL("src", import.meta.url), { recursive: true })) {
  if (!String(file).endsWith(".tsx")) continue;
  const source = readFileSync(new URL(`src/${file}`, import.meta.url), "utf8");
  for (const found of source.matchAll(/<(textarea|input)\b/g)) {
    // The tag runs to the first ">" outside braces.
    let depth = 0;
    let end = found.index;
    for (; end < source.length; end++) {
      const char = source[end];
      if (char === "{") depth++;
      else if (char === "}") depth--;
      else if (char === ">" && depth === 0) break;
    }
    const tag = source.slice(found.index, end);
    const type = tag.match(/\btype="([^"]+)"/)?.[1] ?? "text";
    if (found[1] === "input" && ["checkbox", "radio", "file", "hidden"].includes(type)) continue;
    fields++;
    if (!/\bdir=/.test(tag)) missing.push(`${file}: ${tag.split("\n")[0].trim()}…`);
  }
}
deepStrictEqual(missing, [], "text fields without a direction");
console.log(`fields: ${fields} text fields name their direction`);

// When the stream sends a conversation whole again (earlier text read in
// front, or the page connected again after rows came), each row drawn
// already keeps its key, so React keeps it, opened or not.
const keysBundle = await build({ entryPoints: ["src/screens/conversation/keys.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { keysFor } = await import("data:text/javascript," + encodeURIComponent(keysBundle.outputFiles[0].text));
const row = (text) => ({ t: "assistant", text });
const run = (...steps) => ({ t: "tools", steps: steps.map((text) => ({ t: "call", text })) });
let keyChecks = 0;
const keyed = (before, keys, items, expected, what) => {
  let next = 100;
  deepStrictEqual(keysFor(before, keys, items, () => next++), expected, what);
  keyChecks++;
};
keyed([], [], [row("a"), row("b")], [100, 101], "the first reading: every row is new");
keyed([row("c"), row("d")], [1, 2], [row("a"), row("b"), row("c"), row("d")], [100, 101, 1, 2], "earlier text in front");
keyed([row("a"), row("b")], [1, 2], [row("a"), row("b"), row("c")], [1, 2, 100], "rows the page missed at the end");
keyed([row("a"), run("ls")], [1, 2], [row("a"), run("ls", "cat"), row("done")], [1, 2, 100], "a run that went on keeps its key");
keyed([row("b"), row("c")], [1, 2], [row("a"), row("b"), row("c"), row("d")], [100, 1, 2, 101], "rows in front and at the end");
keyed([row("ok"), row("x"), row("ok")], [1, 2, 3], [row("ok"), row("x"), row("ok"), row("ok")], [1, 2, 3, 100], "the same words twice keep their order");
keyed([row("a"), row("b")], [1, 2], [row("z")], [100], "another conversation altogether");
console.log(`keys: ${keyChecks} checks pass`);
