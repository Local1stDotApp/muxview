#!/usr/bin/env python3
"""Report what agent logs and upstream parsers hold that rules.json doesn't know.

Reads Claude Code logs (by default ~/.claude/projects) the way the apps read
them and lists:
  - origin kinds rules.json has never seen;
  - noted origins (task notifications) whose line lacks the tag the note is made of;
  - wrapper tags in a person's message that no list covers (the shape
    <pasted_content> had before it was added);
  - lines without an origin that look written by the CLI and match no list;
  - what /model and /effort printed, where it names a model, an effort or
    Ultracode in words the lists don't know;
then the commits upstream parsers made to the files rules.json was checked
against, and whether the generated lists are current.

Nothing is written anywhere. Message text is never printed; --refs adds the
file and line of each finding so it can be looked at by hand.

Exit status: 0 when nothing is new, 1 when something is.

Usage: spec/transcripts/drift-check.py [--claude DIR]... [--codex DIR]... [--refs] [--no-upstream]
"""
import argparse
import collections
import importlib.util
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
RULES = os.path.join(HERE, "rules.json")
# Claude Code writes its wrapper tags with a "-" or "_" in the name, which
# keeps a person's <div> or <b> out of the findings.
CLI_TAG = re.compile(r"<([a-z][a-z0-9]*(?:[-_][a-z0-9]+)+)(?=[\s>/])")
# Tags the parsers handle in code rather than through a list.
HANDLED_IN_CODE = {"command-name", "command-message", "command-args"}
COMMAND = re.compile(r"<command-name>(/[\w:-]+)</command-name>")
PRINTED = re.compile(r"<local-command-stdout>(.*?)</local-command-stdout>", re.S)
ANSI = re.compile("\x1b\\[[0-9;]*[A-Za-z]")
EFFORT = r"(?:low|medium|high|xhigh|max|auto)\b"
NAMES_A_PICK = re.compile(r"\b(?:opus|sonnet|haiku|fable|ultracode|%s)" % EFFORT, re.I)
# /effort names them too where it sets nothing: for a word it doesn't take,
# Ultracode where there is none, or an effort the environment pins.
SETS_NOTHING = re.compile(r"\b(?:Options|Usage): |\bCLAUDE_CODE_EFFORT_LEVEL=")
FIRST_MARKED_VERSION = (2, 1, 296)
LINE_LIMIT = 4 * 1024 * 1024


def version_tuple(text):
    """"0.155.0-alpha.9" → (0, 155, 0); anything else sorts first."""
    numbers = re.match(r"\d+(?:\.\d+)*", str(text))
    return tuple(int(part) for part in numbers.group(0).split(".")) if numbers else (0,)


def origin_kind(obj):
    origin = obj.get("origin")
    if isinstance(origin, dict):
        kind = origin.get("kind")
        return kind if isinstance(kind, str) else None
    return origin if isinstance(origin, str) else None


def text_of(content):
    """The text of a message, or None for a tool result."""
    if isinstance(content, str):
        return content
    if not isinstance(content, list):
        return None
    parts = []
    for block in content:
        if not isinstance(block, dict):
            continue
        if block.get("type") == "tool_result":
            return None
        if block.get("type") == "text" and isinstance(block.get("text"), str):
            parts.append(block["text"])
    return "\n".join(parts)


def removing_spans(tag, text):
    """Removes <tag ...>…</tag ...> blocks, as the apps do."""
    out = []
    rest = text
    while True:
        open_at = rest.find("<" + tag)
        if open_at < 0:
            break
        after = rest[open_at + len(tag) + 1: open_at + len(tag) + 2]
        if after not in (">", " ", "\n", "\t"):
            out.append(rest[: open_at + 1])
            rest = rest[open_at + 1:]
            continue
        close_at = rest.find("</" + tag, open_at)
        if close_at < 0:
            break
        end = rest.find(">", close_at)
        out.append(rest[:open_at])
        rest = rest[end + 1:] if end >= 0 else ""
    out.append(rest)
    return "".join(out)


class Finding:
    def __init__(self):
        self.count = 0
        self.sessions = set()
        self.versions = set()
        self.refs = []

    def add(self, ref, version):
        self.count += 1
        self.sessions.add(ref[0])
        if version:
            self.versions.add(version)
        if len(self.refs) < 3:
            self.refs.append(ref)

    def describe(self):
        versions = sorted(self.versions, key=version_tuple)
        span = ""
        if versions:
            span = ", " + (versions[0] if len(versions) == 1 else "%s–%s" % (versions[0], versions[-1]))
        return "%d× in %d session%s%s" % (self.count, len(self.sessions), "" if len(self.sessions) == 1 else "s", span)


class ClaudeScan:
    def __init__(self, rules):
        c = rules["claudeCode"]
        w = c["withoutOrigin"]
        self.person = set(c["personOrigins"])
        self.noted = dict(c["noteOrigins"])
        self.other = set(c["otherOrigins"])
        self.removed = list(c["removedTags"])
        self.unwrapped = list(c["unwrappedTags"])
        self.inputs = dict(c["inputTags"])
        self.outputs = list(c["outputTags"])
        self.pick = re.compile("|".join(
            [re.escape(p) + "`[^`]+`" for p in c["modelOutputs"]]
            + [re.escape(p) + EFFORT for p in c["effortOutputs"]]
            + [re.escape(p) + r"(?:on|off)\b" for p in c["ultracodeOutputs"]]
        ))
        self.command = None
        self.note_tags = dict(w["noteTags"])
        self.note_texts = set(w["noteTexts"])
        self.hidden = list(w["hiddenPrefixes"])
        self.known_person_tags = (
            set(self.removed) | set(self.unwrapped) | set(self.inputs) | set(self.outputs) | HANDLED_IN_CODE
        )
        self.files = 0
        self.versions = set()
        self.origins = collections.Counter()
        self.unmarked = collections.Counter()
        self.new_origins = collections.defaultdict(Finding)
        self.missing_note = collections.defaultdict(Finding)
        self.person_tags = collections.defaultdict(Finding)
        self.unknown_shapes = collections.defaultdict(Finding)
        self.unknown_picks = collections.defaultdict(Finding)

    def scan(self, root):
        for dirpath, _, names in os.walk(root):
            for name in names:
                if name.endswith(".jsonl"):
                    self.scan_file(os.path.join(dirpath, name))

    def scan_file(self, path):
        self.files += 1
        self.command = None
        try:
            handle = open(path, "rb")
        except OSError:
            return
        with handle:
            for number, raw in enumerate(handle, 1):
                if len(raw) > LINE_LIMIT:
                    continue
                if b'"type":"user"' not in raw and b'"queued_command"' not in raw:
                    continue
                try:
                    obj = json.loads(raw)
                except ValueError:
                    continue
                if isinstance(obj, dict):
                    self.line(obj, (path, number))

    def line(self, obj, ref):
        if obj.get("isSidechain"):
            return
        version = obj.get("version") if isinstance(obj.get("version"), str) else None
        if version:
            self.versions.add(version)
        kind_of_line = obj.get("type")
        if kind_of_line == "attachment":
            attachment = obj.get("attachment")
            if not isinstance(attachment, dict) or attachment.get("type") != "queued_command":
                return
            text = text_of(attachment.get("prompt"))
            kind = origin_kind(attachment)
            if text is None:
                return
            if kind is not None:
                self.marked(kind, text, ref, version)
            return
        if kind_of_line != "user" or obj.get("isMeta") or obj.get("isCompactSummary"):
            return
        message = obj.get("message")
        if not isinstance(message, dict):
            return
        text = text_of(message.get("content"))
        if text is None:
            return
        kind = origin_kind(obj)
        if kind is None:
            self.without_origin(text, ref, version)
        else:
            self.marked(kind, text, ref, version)

    def marked(self, kind, text, ref, version):
        self.origins[kind] += 1
        if kind in self.person:
            self.check_person(text, ref, version)
        elif kind in self.noted:
            # The tag may carry attributes (<cross-session-message from="…">).
            if not re.search(r"<%s[\s>]" % re.escape(self.noted[kind]), text):
                self.missing_note[kind].add(ref, version)
        elif kind not in self.other:
            self.new_origins[kind].add(ref, version)

    def check_person(self, text, ref, version):
        # What a paste holds is the person's, tags and all.
        for tag in self.unwrapped:
            text = removing_spans(tag, text)
        for tag in set(CLI_TAG.findall(text)):
            if tag in self.known_person_tags:
                continue
            if ("</" + tag) in text:
                self.person_tags[tag].add(ref, version)

    def without_origin(self, text, ref, version):
        for tag in self.removed:
            text = removing_spans(tag, text)
        trimmed = text.strip()
        if "<command-name>" in text:
            shape = "command"
            command = COMMAND.search(text)
            self.command = command.group(1) if command else None
        elif any(("<%s>" % tag) in text for tag in self.outputs):
            shape = "output"
            if self.command in ("/model", "/effort"):
                self.check_pick(text, ref, version)
            self.command = None
        elif any(("<%s>" % tag) in text for tag in self.inputs):
            shape = "shell input"
        elif any(trimmed.startswith("<%s>" % tag) for tag in self.note_tags):
            shape = "note"
        elif trimmed in self.note_texts:
            shape = "interrupt"
        elif any(trimmed.startswith(prefix) for prefix in self.hidden):
            shape = "hidden"
        else:
            shape = "text"
            first = CLI_TAG.match(trimmed)
            if first and ("</" + first.group(1)) in trimmed:
                self.unknown_shapes["<%s>" % first.group(1)].add(ref, version)
                shape = "unknown"
            elif trimmed.startswith("[") and version_tuple(version) >= FIRST_MARKED_VERSION:
                # Bracketed text with no origin in a marked log: maybe a new CLI notice.
                self.unknown_shapes["[…] (bracketed text)"].add(ref, version)
                shape = "unknown"
        era = "2.1.296+" if version_tuple(version) >= FIRST_MARKED_VERSION else "older"
        self.unmarked["%s %s" % (era, shape)] += 1


    def check_pick(self, text, ref, version):
        """What /model or /effort printed says what the session runs next."""
        printed = PRINTED.search(text)
        said = ANSI.sub("", printed.group(1)).strip() if printed else ""
        if SETS_NOTHING.search(said):
            return
        # Ultracode is also named behind what was set with it ("… · Ultracode on").
        behind = [part for part in said.split(" · ")[1:] if "ultracode" in part.lower()]
        for part in [said] + behind:
            if NAMES_A_PICK.search(part) and not self.pick.match(part):
                self.unknown_picks["%s: %s …" % (self.command, " ".join(part.split()[:3]))].add(ref, version)


def normalized(text):
    return " ".join(text.split())


def codex_shape(text):
    """A block's leading tag (and its name) or heading line."""
    text = text.lstrip()
    tag = re.match(r"</?([A-Za-z_][\w-]*)", text)
    if tag:
        return "<%s>" % tag.group(1), tag.group(1)
    if text.startswith("#"):
        return text.split("\n", 1)[0][:40], None
    return "(text)", None


def label(shape, refs):
    """A heading may be the person's words: shown only with --refs."""
    return shape if refs or not shape.startswith("#") else "# heading"


class CodexScan:
    """Codex logs against Codex's own record of what the person sent."""

    def __init__(self, rules):
        c = rules.get("codex", {})
        self.context_tags = set(c.get("contextTags", []))
        self.context_headings = list(c.get("contextHeadings", []))
        self.item_prefixes = list(c.get("itemPrefixes", []))
        self.files = 0
        self.with_record = 0
        self.records = 0
        self.versions = set()
        self.item_shapes = collections.defaultdict(Finding)
        self.context_shapes = collections.defaultdict(Finding)

    def scan(self, root):
        for dirpath, _, names in os.walk(root):
            for name in names:
                if name.endswith(".jsonl"):
                    self.scan_file(os.path.join(dirpath, name))

    def scan_file(self, path):
        self.files += 1
        records, blocks, version = [], [], None
        try:
            handle = open(path, "rb")
        except OSError:
            return
        with handle:
            for number, raw in enumerate(handle, 1):
                if len(raw) > LINE_LIMIT or not (
                    b'"UserMessage"' in raw or b'"user_message"' in raw or b'"role":"user"' in raw or b'"session_meta"' in raw
                ):
                    continue
                try:
                    obj = json.loads(raw)
                except ValueError:
                    continue
                payload = obj.get("payload") if isinstance(obj, dict) else None
                if not isinstance(payload, dict):
                    continue
                kind, ref = obj.get("type"), (path, number)
                if kind == "session_meta":
                    version = payload.get("cli_version") if isinstance(payload.get("cli_version"), str) else version
                elif kind == "event_msg" and payload.get("type") == "item_completed":
                    item = payload.get("item")
                    if isinstance(item, dict) and item.get("type") == "UserMessage":
                        parts = [c.get("text", "") for c in item.get("content") or [] if isinstance(c, dict) and c.get("type") == "text"]
                        records.append(("\n".join(parts), ref))
                elif kind == "event_msg" and payload.get("type") == "user_message":
                    records.append((payload.get("message") or "", ref))
                elif kind == "response_item" and payload.get("type") == "message" and payload.get("role") == "user":
                    for block in payload.get("content") or []:
                        if isinstance(block, dict) and isinstance(block.get("text"), str):
                            blocks.append((block["text"], ref))
        if version:
            self.versions.add(version)
        if not records:
            # A subagent's thread, or a log older than the record.
            return
        self.with_record += 1
        self.records += len(records)
        sent = [normalized(text) for text, _ in records]
        for text, ref in records:
            start = text.lstrip()
            if start[:1] in ("<", "#") and not any(start.startswith(p) for p in self.item_prefixes):
                self.item_shapes[codex_shape(start)[0]].add(ref, version)
        for text, ref in blocks:
            block = normalized(text)
            if not block or any(block == s or (len(s) >= 8 and (s in block or block in s)) for s in sent):
                continue
            shape, tag = codex_shape(text)
            if tag in self.context_tags:
                continue
            if tag is None and any(text.lstrip().startswith(h) for h in self.context_headings):
                continue
            self.context_shapes[shape].add(ref, version)

    def new_item_shapes(self):
        """Tags, and headings that open the record in more than one session:
        a person may start a message with a heading of their own."""
        return {
            shape: finding for shape, finding in self.item_shapes.items()
            if not shape.startswith("#") or len(finding.sessions) > 1
        }


def upstream_findings(rules):
    """New commits upstream to the files rules.json was checked against."""
    findings = []
    notes = []
    for item in rules.get("upstream", []):
        repo, reviewed = item["repo"], item["reviewed"]
        try:
            since = subprocess.run(
                ["gh", "api", "repos/%s/commits/%s" % (repo, reviewed), "--jq", ".commit.committer.date"],
                capture_output=True, text=True, timeout=60,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            notes.append("%s: can't ask GitHub (%s)" % (repo, error))
            continue
        if since.returncode != 0:
            notes.append("%s: can't ask GitHub (%s)" % (repo, since.stderr.strip()[:120]))
            continue
        date = since.stdout.strip()
        for path in item["paths"]:
            listed = subprocess.run(
                ["gh", "api", "repos/%s/commits?path=%s&since=%s&per_page=50" % (repo, path, date),
                 "--jq", '.[] | [.sha[0:9], .commit.committer.date[0:10], (.commit.message | split("\\n")[0])] | @tsv'],
                capture_output=True, text=True, timeout=60,
            )
            if listed.returncode != 0:
                notes.append("%s %s: can't ask GitHub (%s)" % (repo, path, listed.stderr.strip()[:120]))
                continue
            commits = [l for l in listed.stdout.splitlines() if l and not reviewed.startswith(l.split("\t")[0])]
            if commits:
                findings.append(("%s %s" % (repo, path), commits))
    return findings, notes


def generated_current():
    spec = importlib.util.spec_from_file_location("generate", os.path.join(HERE, "generate.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    with open(module.RULES, encoding="utf-8") as handle:
        rules = json.load(handle)
    stale = []
    for path, text in module.outputs(rules):
        try:
            with open(path, encoding="utf-8") as handle:
                if handle.read() == text:
                    continue
        except FileNotFoundError:
            pass
        stale.append(os.path.relpath(path, module.ROOT))
    return stale


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--claude", action="append", help="a Claude Code projects folder (default ~/.claude/projects)")
    parser.add_argument("--codex", action="append", help="a Codex sessions folder (default ~/.codex/sessions)")
    parser.add_argument("--refs", action="store_true", help="print the file and line of each finding")
    parser.add_argument("--no-upstream", action="store_true", help="don't ask GitHub about upstream parsers")
    args = parser.parse_args()
    with open(RULES, encoding="utf-8") as handle:
        rules = json.load(handle)
    new = 0

    def section(title, findings):
        nonlocal new
        if not findings:
            print("  %s: none" % title)
            return
        print("  %s:" % title)
        for name, finding in sorted(findings.items(), key=lambda item: -item[1].count):
            new += 1
            print("    NEW  %-34s %s" % (label(name, args.refs), finding.describe()))
            if args.refs:
                for path, number in finding.refs:
                    print("           %s:%d" % (path, number))

    roots = args.claude or [os.path.expanduser("~/.claude/projects")]
    claude = ClaudeScan(rules)
    for root in roots:
        if os.path.isdir(root):
            claude.scan(root)
    versions = sorted(claude.versions, key=version_tuple)
    print("Claude Code: %d log files%s" % (claude.files, (", versions %s–%s" % (versions[0], versions[-1])) if versions else ""))
    print("  origins: " + (", ".join("%s %d" % kv for kv in claude.origins.most_common()) or "none"))
    print("  lines without an origin: " + (", ".join("%s %d" % kv for kv in sorted(claude.unmarked.items())) or "none"))
    section("origin kinds rules.json doesn't list", claude.new_origins)
    section("noted origins missing the note's tag", claude.missing_note)
    section("tags in a person's message no list covers", claude.person_tags)
    section("CLI-looking lines without an origin that no list covers", claude.unknown_shapes)
    section("picks in /model and /effort worded as no list knows", claude.unknown_picks)

    codex = CodexScan(rules)
    for root in args.codex or [os.path.expanduser("~/.codex/sessions")]:
        if os.path.isdir(root):
            codex.scan(root)
    versions = sorted(codex.versions, key=version_tuple)
    print("Codex: %d log files%s, %d with Codex's record of what was sent (%d messages)" % (
        codex.files, (", versions %s–%s" % (versions[0], versions[-1])) if versions else "",
        codex.with_record, codex.records))
    if codex.files:
        section("shapes in Codex's record no list covers", codex.new_item_shapes())
        section("context sent in the person's name that no list covers", codex.context_shapes)

    print("Upstream parsers:")
    if args.no_upstream:
        print("  not asked")
    else:
        findings, notes = upstream_findings(rules)
        for note in notes:
            print("  " + note)
        if not findings and not notes:
            print("  no commits since the review")
        for name, commits in findings:
            new += 1
            print("  NEW  %s: %d commit%s since the review" % (name, len(commits), "" if len(commits) == 1 else "s"))
            for commit in commits[:5]:
                print("         " + commit.replace("\t", "  "))

    stale = generated_current()
    print("Generated lists: " + ("current" if not stale else "OUT OF DATE, run spec/transcripts/generate.py"))
    new += len(stale)

    print("\n%s" % ("Nothing new." if not new else "%d thing%s to look at (see spec/transcripts/README.md)." % (new, "" if new == 1 else "s")))
    sys.exit(1 if new else 0)


if __name__ == "__main__":
    main()
