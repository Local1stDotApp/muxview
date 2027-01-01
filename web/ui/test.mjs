// Runs the shared samples in spec/completion/cases.json and spec/find/cases.json
// against the page's completion and Find code, as the Kotlin and Swift tests
// run them, then the page's other checks. `npm test`.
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

// What goes back to an earlier session, as the core's AgentResume::asked
// reads it: the agent's own command, alone, with words or with a whole id.
// The commands are the core's list.
const resumeBundle = await build({ entryPoints: ["src/core/resume.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { resumeAsked } = await import("data:text/javascript," + encodeURIComponent(resumeBundle.outputFiles[0].text));
const wholeId = "0c11aa00-1111-4222-8333-444455556666";
const resumes = [
  ["/resume", "claude", { session: null, words: "" }],
  ["/continue", "claude", { session: null, words: "" }],
  ["/continue", "codex", null],
  ["/resume", "codex", { session: null, words: "" }],
  ["/resume", "grok", { session: null, words: "" }],
  ["/resume", "agy", { session: null, words: "" }],
  ["  /resume   the bean  bed \n", "claude", { session: null, words: "the bean  bed" }],
  ["/resume\tbeans", "codex", { session: null, words: "beans" }],
  [`/resume ${wholeId.toUpperCase()}`, "claude", { session: wholeId, words: "" }],
  [`/resume ${wholeId.slice(0, 8)}`, "claude", { session: null, words: "0c11aa00" }],
  [`/resume ${wholeId} now`, "claude", { session: null, words: `${wholeId} now` }],
  ["/resumed", "claude", null],
  ["/Resume", "claude", null],
  ["please /resume", "claude", null],
  ["/resume\nthe beans", "claude", null],
  ["/resume the\r\nbeans", "claude", null],
  ["", "claude", null],
  ["/resume", "another", null],
];
for (const [text, kind, expected] of resumes) deepStrictEqual(resumeAsked(text, kind), expected, `${JSON.stringify(text)} to ${kind}`);
const listedCommands = readFileSync(new URL("../../core/src/agent_resume.rs", import.meta.url), "utf8").match(/AgentKind::Claude => &\[([^\]]*)\]/)[1];
for (const [, command] of listedCommands.matchAll(/"([^"]+)"/g)) deepStrictEqual(resumeAsked(command, "claude")?.words, "", `${command}, as the core has it`);
console.log(`resume: ${resumes.length} samples pass`);

// The shared samples in spec/find/cases.json against Find's matching
// (fold.ts), as TranscriptSearch's tests run them in the apps: the ranges a
// row marks, and the count find.ts makes of each place's matches.
const foldBundle = await build({ entryPoints: ["src/core/fold.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { ranges, countOf, needleOf } = await import("data:text/javascript," + encodeURIComponent(foldBundle.outputFiles[0].text));
const findCases = JSON.parse(readFileSync(new URL("../../spec/find/cases.json", import.meta.url), "utf8")).cases;
for (const sample of findCases) {
  deepStrictEqual(ranges(sample.needle, sample.text), sample.ranges, sample.name);
  deepStrictEqual(countOf(needleOf(sample.needle), sample.text), sample.ranges.length, sample.name);
}
console.log(`find: ${findCases.length} samples pass`);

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

// The block under the conversation: what its rows say, in the terminal's
// order, and that each keeps its key while others come and go, so a
// workflow's bar moves on from where it was. The switcher and the start
// options come in the same bundle, as they use the same strings.
const switchBundle = await build({
  stdin: {
    contents: ["background", "l10n", "options", "switcher", "toast"].map((name) => `export * from "./src/core/${name}";`).join("\n"),
    resolveDir: ".",
    loader: "ts",
  },
  bundle: true, format: "esm", write: false, target: "es2022",
});
const core = await import("data:text/javascript," + encodeURIComponent(switchBundle.outputFiles[0].text));
await core.loadStrings(["en"]);
let blockChecks = 0;
const block = (actual, expected, what) => { deepStrictEqual(actual, expected, what); blockChecks++; };
const words = (rows) => rows.map((shown) => shown.parts.join(" · ").replaceAll("\u00a0", " "));
const flow = (name, state = "running", percent = 40, stats = null) => ({ name, state, percent, stats });
const garden = {
  agents: [{ name: "general-purpose", activity: "Count the beans", stats: "6s · ↓ 31.2k tokens" }, { name: "Explore", activity: null, stats: null }],
  moreAgents: 5,
  workflows: [flow("plant-the-garden", "running", 85, "8/9 · 49m06s · ↓ 2.2m tokens"), flow("water-it", "completed", 100, "4/4"), flow("weed-it", "failed", 40)],
  shells: 1,
  titles: ["Sleep a while"],
};
const shownRows = core.backgroundRows(garden, "claude");
block(words(shownRows), ["general-purpose · Count the beans · 6s · ↓ 31.2k tokens", "Explore", "More agents: 5", "plant-the-garden · 8/9 · 49m06s · ↓ 2.2m tokens", "water-it · 4/4", "weed-it", "Shell commands: 1 · Sleep a while"], "every kind of row, in order");
block(shownRows[0].parts, ["general-purpose", "Count the beans", "6s", "↓\u00a031.2k\u00a0tokens"], "each figure stays whole where the row wraps");
block(shownRows.map((shown) => shown.workflow?.percent ?? null), [null, null, null, 85, 100, 40, null], "a bar for each workflow");
block(core.backgroundSpoken(shownRows), "In the background. general-purpose, Count the beans, 6s, ↓ 31.2k tokens. Explore. More agents: 5. plant-the-garden, 8/9, 49m06s, ↓ 2.2m tokens. water-it, Finished, 4/4. weed-it, Stopped, or something in it failed. Shell commands: 1, Sleep a while", "one text for a screen reader");
block(core.backgroundRows(null, "claude"), [], "nothing runs");
block(words(core.backgroundRows({ shells: 0, agents: [], moreAgents: 0, workflows: [flow("plant-the-garden")], titles: [] }, "claude")), ["plant-the-garden"], "a row only where there is something to say");
block(words(core.backgroundRows({ shells: 2, agents: [{ name: "Explore", activity: null, elapsed: "6s" }], titles: [] }, "claude")), ["Explore · 6s", "Shell commands: 2"], "from a server of the version before");
block(words(core.backgroundRows({ shells: 1, commands: null }, "codex")), ["Shell commands: 1", core.t("agent_codex_background_hint")], "Codex counts, and says how to ask");
block(words(core.backgroundRows({ shells: 2, commands: ["sleep 60", "top"] }, "codex")), ["Shell commands: 2 · sleep 60, top"], "until /ps named them");
const flows = (before, ...workflows) => core.backgroundRows({ shells: 0, workflows }, "claude", before);
const three = flows([], flow("plant"), flow("water"), flow("weed"));
const [plant, water, weed] = three.map((shown) => shown.key);
block(new Set([plant, water, weed]).size, 3, "a key each");
block(flows(three, flow("water", "running", 60), flow("weed", "failed")).map((shown) => shown.key), [water, weed], "one gone: the others keep theirs");
const twins = flows([], flow("plant", "completed", 100), flow("plant", "running", 20));
block(flows(twins, flow("plant", "running", 25))[0].key, twins[1].key, "of two of one name, the ended one is the one that went");
block(flows(twins, flow("plant", "completed", 100), flow("plant", "completed", 100)).map((shown) => shown.key), twins.map((shown) => shown.key), "ended, it keeps its key");
block(flows(twins, flow("plant", "completed", 100), flow("plant"), flow("plant")).slice(0, 2).map((shown) => shown.key), twins.map((shown) => shown.key), "another of that name comes after them");
console.log(`background: ${blockChecks} checks pass`);

// Ultracode, Claude Code's switch beside the effort's levels: in the line
// under the title and the menu of a running session, switched with the call
// the server takes, and before Continue.
let ultracodeChecks = 0;
const ultra = (actual, expected, what) => { deepStrictEqual(actual, expected, what); ultracodeChecks++; };
globalThis.window = { setTimeout: () => 0 };
const calls = [];
const settled = () => new Promise((done) => setTimeout(done, 0));
let offers = { modes: ["default"], models: ["opus"], efforts: ["low", "max"], ultracode: true };
let outcome = { done: true };
let refusal = null;
globalThis.fetch = async (url, { method, headers, body }) => {
  const answer = (data, status = 200) => ({ ok: status < 400, status, text: async () => JSON.stringify(data) });
  if (method === "GET") return answer({ choices: String(url).endsWith("/choices") ? { ...offers, models: [], efforts: { "": ["low", "max"] } } : offers });
  calls.push([String(url), headers["X-Muxview"], JSON.parse(body)]);
  return refusal ? answer(refusal, 409) : answer(outcome);
};
const seen = { live: { herdr: "running", agent: "default/w1:p1", status: "idle" }, runs: { mode: "default", model: "Opus 5.6", alias: "opus", effort: "max", plan: false, ultracode: true } };
const switcherOf = (kind) => core.createSwitcher({
  base: "/api/s", stream: () => "stream-1", hostId: "lab", kind, hostName: () => "lab", live: () => seen.live, runs: () => seen.runs,
  holding: () => {}, changed: () => {}, find: { can: () => false, start: () => {} },
});
const claude = switcherOf("claude");
const rowOf = (title) => claude.state().menu.find((shown) => shown.title === title);
const openPage = async (title) => { claude.toggleMenu(true); await settled(); if (title) rowOf(title).act(); };
ultra(claude.subtitle(), "Opus 5.6 · Effort: Max · Ultracode · Manual", "under the title, right after the effort");
await openPage();
ultra(rowOf("Effort").value, "Max · Ultracode", "the Effort row sums both up");
seen.runs = { ...seen.runs, effort: null };
claude.pageChanged();
ultra([rowOf("Effort").value, claude.subtitle()], ["Ultracode", "Opus 5.6 · Ultracode · Manual"], "alone while no level is known");
seen.runs = { ...seen.runs, effort: "max" };
rowOf("Effort").act();
const levels = claude.state().menu.map((shown) => (shown === "divider" ? shown : [shown.title, shown.checked ?? null]));
ultra(levels, [["Back", null], ["Low", false], ["Max", true], "divider", ["Ultracode", true]], "set apart from the levels, neither changing the other");
const switchable = () => [rowOf("Ultracode"), rowOf("Max")].map((shown) => [shown.detail, shown.disabled]);
const offered = [["Plans a dynamic workflow for each substantive task. Uses more tokens.", false], [null, false]];
ultra(switchable(), offered, "while it waits: what it does");
seen.live = { ...seen.live, status: "blocked" };
claude.pageChanged();
ultra(switchable(), [["After you answer Claude Code", true], ["After you answer Claude Code", true]], "at a question: when it can, as the levels do");
seen.live = { ...seen.live, status: "working" };
claude.pageChanged();
ultra(switchable(), offered, "while it works: as while it waits");
rowOf("Ultracode").act();
await settled();
ultra([calls.at(-1), claude.state().menuOpen], [["/api/s/switch", "1", { what: "ultracode", value: "off", stream: "stream-1" }], false], "a tap switches it off");
seen.runs = { ...seen.runs, ultracode: false };
outcome = { question: { title: "Switch?", message: "", choices: [{ key: "1", label: "Yes" }, { key: "2", label: "No, go back" }] }, effort: "max", ultracode: true };
await openPage("Effort");
ultra(rowOf("Ultracode").checked, false, "off");
rowOf("Ultracode").act();
await settled();
ultra([calls.at(-1)[2].value, claude.state().dialog?.kind], ["on", "question"], "Claude Code may ask before it switches it on");
claude.state().dialog.answer(0);
await settled();
ultra(calls.at(-1), ["/api/s/answer", "1", { key: "1", effort: "max", ultracode: true }], "the answer that goes ahead says what is on then");
await openPage("Effort");
rowOf("Ultracode").act();
await settled();
claude.state().dialog.answer(1);
await settled();
ultra(calls.at(-1), ["/api/s/answer", "1", { key: "2", effort: null }], "the other one changes nothing");
refusal = { error: "no such row", code: "choice_missing" };
await openPage("Effort");
rowOf("Ultracode").act();
await settled();
const said = () => core.currentToasts().at(-1).message;
ultra(said(), "Claude Code’s menu has no “Ultracode”, so nothing was changed.", "a model without it: said by name");
refusal = { error: "Claude Code is waiting at a question", code: "agent_blocked" };
await openPage("Effort");
rowOf("Ultracode").act();
await settled();
ultra(said(), "Claude Code is asking you something. Answer it first, then try again.", "a question that came up meanwhile");
refusal = null;
outcome = { bypass: { command: "claude --dangerously-skip-permissions", options: { effort: "max", model: null, ultracode: true } } };
await openPage("Permissions");
rowOf("Manual").act();
await settled();
refusal = { error: "Claude Code is busy", code: "agent_busy" };
claude.state().dialog.restart();
await settled();
ultra([calls.at(-1), said()], [["/api/s/restart", "1", { effort: "max", model: null, ultracode: true }], "Claude Code is busy. Try again when it’s waiting for you."], "a restart keeps what runs, and only it needs Claude Code at rest");
refusal = null;
offers = { ...offers, ultracode: undefined };
await openPage("Effort");
ultra([claude.state().menu.at(-1).title, claude.state().menu.includes("divider")], ["Max", false], "a server of the version before can't switch it: not offered");
claude.toggleMenu(false);
offers = { ...offers, ultracode: true };
seen.live = { herdr: "running" };
claude.pageChanged();
await openPage();
ultra([claude.state().menu.map((shown) => shown.title), rowOf("Ultracode").checked], [["Permissions", "Effort", "Ultracode"], false], "before Continue: right after Effort, off by default");
rowOf("Ultracode").act();
ultra([rowOf("Ultracode").checked, claude.state().menuOpen, core.savedOptions("lab", "claude")], [true, true, { ultracode: true }], "a tap shows at once, and is kept");
ultra(core.startSummary({ mode: "plan", effort: "max", ultracode: true }, "claude"), "Plan mode · Effort: Max · Ultracode", "summed up after the effort");
ultra(core.startSummary(core.savedOptions("lab", "claude"), "claude"), "Ultracode", "or alone");
rowOf("Ultracode").act();
ultra([rowOf("Ultracode").checked, core.startSummary(core.savedOptions("lab", "claude"), "claude")], [false, null], "and off again");
console.log(`ultracode: ${ultracodeChecks} checks pass`);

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

// The page's bar moves as far as the page scrolls, whoever scrolls it, and is
// never below the window's top: a reader's step to the page's top (the Home
// key, the scrollbar) once left it where it lay, in the middle of the window.
const barBundle = await build({ entryPoints: ["src/ui/bar-follow.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { BarFollower, scrollPage, holdBar } = await import("data:text/javascript," + encodeURIComponent(barBundle.outputFiles[0].text));
const BAR = 60;
const sheet = { scrollHeight: 5000 };
const hearing = new Set();
const view = {
  scrollY: 0,
  innerHeight: 800,
  addEventListener: (_type, heard) => hearing.add(heard),
  removeEventListener: (_type, heard) => hearing.delete(heard),
  scrollTo: (_x, y) => { view.scrollY = Math.min(Math.max(y, 0), sheet.scrollHeight - view.innerHeight); },
};
globalThis.window = view;
globalThis.document = { documentElement: sheet };
const layer = { firstElementChild: { offsetHeight: BAR }, dataset: {}, y: 0, style: { setProperty: (_name, value) => { layer.y = parseFloat(value); } } };
const scrolled = () => { for (const heard of hearing) heard(); };
/** The reader scrolls the page. */
const reader = (to) => { view.scrollTo(0, to); scrolled(); };
/** The page scrolls itself; the browser's event comes after. */
const own = (to) => { scrollPage(to); scrolled(); };
/** The page's height changes; a page past its new end is put on it. */
const resized = (height) => { sheet.scrollHeight = height; const before = view.scrollY; view.scrollTo(0, before); if (view.scrollY !== before) scrolled(); };
/** Where the bar's top is in the window. */
const barTop = () => (layer.dataset.bar === "pinned" ? 0 : layer.dataset.bar === "away" ? -BAR : layer.y - view.scrollY);
let barChecks = 0;
const bar = (expected, what) => { deepStrictEqual(barTop(), expected, what); barChecks++; };
const gone = (what) => { deepStrictEqual(barTop() <= -BAR, true, `${what}: at ${barTop()}`); barChecks++; };
const follower = new BarFollower(layer);
follower.start();
bar(0, "a page opens with its bar");
reader(300); gone("scrolled down, it went with the page");
reader(280); bar(-40, "up 20: 20 of it back, from just above the window");
reader(200); bar(0, "further up it stays at the window's top");
reader(250); bar(-50, "down again it leaves from there");
reader(0); bar(0, "to the page's top in one step: in its place, not where it lay");
reader(1000); reader(990); own(400); bar(-50, "the page scrolls itself up: as much in sight as was");
reader(2000); reader(1900); reader(2000); own(1200); gone("out of sight just above, it stays so when the page scrolls itself up past it");
reader(1190); bar(-50, "and comes back with the reader's next scroll up");
reader(3000); resized(8000); own(6000); gone("earlier rows read in front: still out of sight");
reader(5900); bar(0, "the reader's scroll up brings it back");
own(900); bar(0, "at the window's top it stays, wherever the page scrolls itself");
own(0); reader(40); bar(-40, "at the page's top it is in the page");
reader(7200); reader(7190); resized(7900); bar(-50, "the page got shorter at its end: the reader didn't scroll");
holdBar(true); bar(0, "held with part of it showing, it shows whole");
reader(7000); bar(0, "and stays while the page is held");
holdBar(false); reader(7100); gone("let go, it leaves with the page again");
holdBar(true); gone("held while gone, it stays away");
holdBar(false); reader(7090); bar(-50, "let go, it waits just above the window");
// Any mix of the reader's scrolls, the page's own and a page that grows or shrinks.
let dice = 7;
const roll = (below) => { dice = (dice * 1664525 + 1013904223) % 4294967296; return Math.floor((dice / 4294967296) * below); };
for (let step = 0; step < 4000; step++) {
  const end = sheet.scrollHeight - view.innerHeight;
  const from = view.scrollY;
  const before = barTop();
  const shown = before > -BAR;
  const kind = roll(10);
  const to = roll(4) === 0 ? [0, end, from + 30, from - 30][roll(4)] : roll(end + 1);
  let expected = null;
  if (kind < 5) {
    reader(to);
    const moved = view.scrollY - from;
    // Down, it leaves with the page; up, it comes in from just above the window.
    expected = moved >= 0 ? before - moved : Math.min(0, Math.max(before, -BAR) - moved);
  } else if (kind < 8) {
    own(to);
    if (shown) expected = before;
  } else {
    resized(1000 + roll(9000));
    if (shown) expected = before;
  }
  const now = barTop();
  // Not above the page's own top either: there it is in its place.
  if (expected !== null) expected = Math.max(expected, -view.scrollY) || 0;
  const what = `step ${step}: page ${from} → ${view.scrollY}, bar ${before} → ${now}`;
  if (expected !== null) deepStrictEqual(now, expected, what);
  else deepStrictEqual(now <= Math.max(-BAR, -view.scrollY), true, `${what}: out of sight, it stays so`);
  deepStrictEqual(now <= 0 && layer.y >= 0, true, `${what}: never below the window's top`);
  barChecks++;
}
follower.stop();
console.log(`bar: ${barChecks} checks pass`);

// iOS, while a conversation's screen follows the keyboard: a drag is the
// browser's only where a box under the finger has more than it shows. Any
// other one panned the page, and the composer came to rest above the keyboard.
const holdBundle = await build({ entryPoints: ["src/ui/page-hold.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const { holdPage } = await import("data:text/javascript," + encodeURIComponent(holdBundle.outputFiles[0].text));
const touchHeard = {};
globalThis.document = {
  addEventListener: (type, heard) => { touchHeard[type] = heard; },
  removeEventListener: (type, heard) => { if (touchHeard[type] === heard) delete touchHeard[type]; },
};
globalThis.getComputedStyle = (box) => box.style;
/** A box: how it overflows, how much it holds and shows, and what it is in. */
const part = (parentElement, overflowY = "visible", holds = 100, shows = 100, overflowX = "visible", wide = 300) => ({ parentElement, style: { overflowY, overflowX, position: "static" }, scrollHeight: holds, clientHeight: shows, scrollWidth: wide, clientWidth: 300 });
const fixed = (box) => { box.style.position = "fixed"; return box; };
// The screen holds the bar, the conversation's scroller and the composer side by side, as kit.tsx draws them.
const screenBox = part(part(null, "hidden"), "hidden");
const longTalk = part(screenBox, "auto", 4000, 432);
const shortTalk = part(screenBox, "auto", 432, 432);
const titleText = part(part(fixed(part(screenBox)), "hidden"), "hidden");
const composerBox = fixed(part(screenBox));
const emptyField = part(part(composerBox), "auto", 44, 44);
const longDraft = part(part(composerBox), "auto", 400, 173);
const wideCode = part(part(shortTalk), "auto", 80, 80, "auto", 900);
const floating = part(fixed(part(longTalk)));
/** A finger comes down on [target] and moves by (dx, dy); whether the page called the browser's own move off. */
const dragged = (target, dx, dy, { fingers = 1, cancelable = true } = {}) => {
  const at = (x, y) => Array.from({ length: fingers }, () => ({ clientX: x, clientY: y }));
  let calledOff = false;
  touchHeard.touchstart?.({ touches: at(200, 400), target });
  touchHeard.touchmove?.({ touches: at(200 + dx, 400 + dy), target, cancelable, preventDefault: () => { calledOff = true; } });
  return calledOff;
};
let holdChecks = 0;
const stays = (target, dx, dy, expected, what, how) => { deepStrictEqual(dragged(target, dx, dy, how), expected, what); holdChecks++; };
stays(titleText, 0, 60, false, "the page scrolls: every drag is the browser's");
holdPage(true);
stays(titleText, 0, 60, true, "from the bar's title, cut with an ellipsis: the page stays");
stays(titleText, 0, -40, true, "and upward from it");
stays(emptyField, 0, -170, true, "from the empty message box: it scrolls, but has nothing to scroll");
stays(longDraft, 0, -60, false, "a long message scrolls in its box");
stays(longTalk, 0, 120, false, "the conversation scrolls in its screen");
stays(shortTalk, 0, -150, true, "a conversation shorter than the screen: the page stays");
stays(wideCode, -80, 6, false, "wide code in it scrolls sideways");
stays(wideCode, 6, -80, true, "but takes no drag up or down");
stays(floating, 0, -80, true, "a fixed box drawn inside the conversation doesn't scroll with it");
stays(titleText, 0, 60, false, "two fingers zoom", { fingers: 2 });
stays(shortTalk, 0, -150, false, "a move the browser already scrolls for is left alone", { cancelable: false });
holdPage(false);
stays(titleText, 0, 60, false, "let go: every drag is the browser's again");
deepStrictEqual(Object.keys(touchHeard), [], "and nothing listens");
console.log(`page hold: ${holdChecks + 1} checks pass`);

// What is open: in opening order, one place each; closing one goes back to
// the one shown before it; the next one waiting is found going around; a
// session's new id keeps its place.
const openBundle = await build({ entryPoints: ["src/core/open.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const keptOpen = new Map([["muxview.open", JSON.stringify([{ host: "h", kind: "claude", session: "kept", hostName: "studio", title: "Kept" }, { nonsense: true }])]]);
globalThis.sessionStorage = { getItem: (key) => keptOpen.get(key) ?? null, setItem: (key, value) => keptOpen.set(key, String(value)) };
const openRow = await import("data:text/javascript," + encodeURIComponent(openBundle.outputFiles[0].text));
const openAt = (session, kind = "claude") => ({ host: "h", kind, session });
const openIds = () => openRow.openSessions().map((one) => one.session);
let openChecks = 0;
const openIs = (actual, expected, about) => {
  deepStrictEqual(actual, expected, about);
  openChecks++;
};
openIs(openIds(), ["kept"], "kept for a reload, nonsense aside");
for (const session of ["a", "b", "c"]) openRow.showing(openAt(session), "studio");
openRow.showing(openAt("a"), "studio");
openIs(openIds(), ["kept", "a", "b", "c"], "opening order, once each");
openIs(openRow.alongOpen("h/claude/a", 1)?.session, "b", "the next");
openIs(openRow.alongOpen("h/claude/c", 1), null, "nothing past the end");
openIs(openRow.alongOpen("h/claude/c", 1, true)?.session, "kept", "around by key");
openRow.markOpen("h", "claude", { sessions: { b: { live: "blocked" }, c: { live: "working" } } });
openIs(openRow.openSessions().map((one) => one.state), [null, null, "waiting", "working"], "who waits, who works");
openIs(openRow.nextWaiting("h/claude/c")?.session, "b", "the next waiting, around");
openIs(openRow.nextWaiting("h/claude/b"), null, "none but itself");
openRow.renameOpen("h", "claude", "b", "b2", true);
openIs(openIds(), ["kept", "a", "b2", "c"], "a new id, the same place");
openIs(openRow.closeOpen("h/claude/a")?.session, "c", "back to the one shown before");
openIs(openRow.closeOpen("h/claude/c")?.session, "b2", "and before that");
openIs(openRow.closeOpen("h/claude/b2")?.session, "kept", "else a neighbour");
openIs(openRow.closeOpen("h/claude/kept"), null, "else nothing");
openIs(JSON.parse(keptOpen.get("muxview.open")), [], "and nothing kept");
console.log(`what is open: ${openChecks} checks pass`);
