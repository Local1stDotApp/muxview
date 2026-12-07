// Runs the shared samples in spec/completion/cases.json against the page's
// completion code, as the Kotlin and Swift tests run them. `npm test`.
import { build } from "esbuild";
import { readFileSync } from "node:fs";
import { deepStrictEqual } from "node:assert";

const bundle = await build({ entryPoints: ["src/completion-text.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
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
const attach = await build({ entryPoints: ["src/attach.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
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
const draftsBundle = await build({ entryPoints: ["src/drafts.ts"], bundle: true, format: "esm", write: false, target: "es2022" });
const kept = new Map();
globalThis.localStorage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)) };
const { draft, setDraft, moveDraft } = await import("data:text/javascript," + encodeURIComponent(draftsBundle.outputFiles[0].text));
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
console.log(`drafts: ${draftChecks} checks pass`);
