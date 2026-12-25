# Agent transcripts

How the Muxview clients tell a person's message from text the CLI wrote
into the conversation (task notifications, messages from other
sessions, notes for the model).

Claude Code 2.1.296 and later marks every user line with `origin.kind`. The
apps show a line as the person's only when it is `human`; a task
notification becomes a grey note made of its summary, and every other
origin is hidden. A new kind of inserted text therefore needs no rule.
Lines without an origin (older logs, slash commands, command output,
interrupts) go through a short set of lists.

Claude Code also logs what `/model` and `/effort` set, in words of its own.
The clients take from those lines which model and effort a session runs, so
the words such a line opens with are listed here too.

Codex is read with `CodexUserText` (in `core/src/transcript/session_transcript.rs`).
Its own record of what the person sent (`UserMessage` items) still holds
Codex Desktop's file list and question answers, so it would need the same
rules; on 937 real messages from one Codex Desktop install the current
reading matched it every time. The drift check uses that record as the reference instead: context
blocks Codex sends in the person's name that the `codex` lists in
`rules.json` don't know are reported.

| File | What it is |
| --- | --- |
| `rules.json` | The lists, and the upstream parser files they were last checked against. |
| `generate.py` | Writes the Rust form (`core/src/transcript/claude_transcript_rules.rs`) of `rules.json`, which the core compiles. `--check` only reports. |
| `cases.json` | Log samples and what the screen shows for them. The core's tests run every case (`shared_samples`), and the Kotlin and Swift libraries' tests run them again through `ffi/` (`SessionTranscriptTest.sharedSamples`, `SessionTranscriptTests.testSharedSamples`); the Feishu bridge's run the Claude Code ones. Each entry is `[kind, text]`; a note adds a third element, the mark the terminal sets before it (`⎿` under the line before, `●`, `◯`/`✔`/`✘`, `›`, `※`, Codex's `■`, `•`, `⚠`), so every reader sets it off the same way. |
| `drift-check.py` | Reads real logs and the upstream parsers and lists what the rules don't know. Read-only; prints counts and tag names, never message text (`--refs` adds file:line). |

## When the drift check reports something

Run the check on a machine where the CLIs are used every day; it reads
`~/.claude` and `~/.codex` by default. The maintainers run it weekly. Run it
by hand with `spec/transcripts/drift-check.py --refs`.
For Codex logs on another machine, copy them read-only and point `--codex` at the copy:

```bash
mkdir -p /tmp/codex-copy && ssh <host> 'tar -C ~/.codex -cf - sessions' | tar -C /tmp/codex-copy -xf -
spec/transcripts/drift-check.py --codex /tmp/codex-copy/sessions --refs
```

1. Look at a few of the listed lines (`--refs`) and decide what each is:
   - a new `origin.kind`: it is already hidden. Add it to `otherOrigins`, or
     to `noteOrigins` if it should show as a note;
   - a tag inside a person's message: `removedTags` if the CLI added it for
     the model, `unwrappedTags` if it wraps what the person sent;
   - a line without an origin: the matching `withoutOrigin` list;
   - a pick in `/model` or `/effort` in new words: its opening words in
     `modelOutputs` or `effortOutputs`, or in `ultracodeOutputs` where it
     tells that Ultracode went on or off;
   - Codex context: check whether `CodexUserText` already hides it (a block
     made only of snake_case tags is hidden); fix it there if not, then add
     the shape to `contextTags`, `contextHeadings` or `itemPrefixes`;
   - upstream commits: read the diff, carry over anything that applies,
     then set `reviewed` to the commit you read.
2. Add a case to `cases.json` for each new shape, with made-up words.
3. Run `spec/transcripts/generate.py`, then `cargo test --workspace`, which
   also checks that the compiled lists match `rules.json`.

Upstream parsers watched (all MIT or Apache-2.0; logic is ported, no code
is copied): `agentclientprotocol/claude-agent-acp` (`src/message-filters.ts`),
`jazzyalex/agent-sessions` (`MessageOriginClassifier.swift`) and
`daaain/claude-code-log` (`factories/`).
