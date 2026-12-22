#!/usr/bin/env python3
"""Writes a session the way Grok Build 2 keeps one (checked with 2.0.25): a
folder agent-host/sessions/<id>/ in Grok's own, with meta.json and
session.sqlite. The database holds blobs under their SHA-256: the messages as
the model gets them (JSON), and protobuf records for the conversation. The
newest root names the turns, a turn its message and its steps. Grok writes a
new turn and a new root at every step and keeps the old ones, and so does this.

  grok_store.py <Grok's folder> < session.json

seed.py and the tests of core/ use it. A session:

  {"id": "<uuid>", "cwd": "/home/…", "title": "…", "model": "…", "at": <ms>,
   "opened": true,      what Grok's screen leaves; false for a subagent's
   "live": false,       leave the journal there, as while Grok runs
   "turns": [
     {"user": "…", "ms": 5200, "outcome": 1, "words": "", "effort": "high",
      "simulated": false, "images": 0, "compacted": {"after": 1, "summary": "…"},
      "steps": [{"say": "…"}, {"think": "…"},
                {"tool": "Shell", "args": {…}, "result": "exit: 0\\n…", "error": false}]},
     {"shell": "ls", "stdout": "…", "stderr": "", "code": 0}],
   "running": {"tool": "Shell", "args": {…}}}

outcome is 1 for a turn that came to its end, 2 for a stopped one, 3 for one
that failed, with what Grok says about it in words; without ms the turn is
still under way. A second call with more turns adds to the database.
"""
import datetime
import hashlib
import json
import os
import shutil
import sqlite3
import sys

# The place of each tool in the record of a step.
TOOLS = {"Shell": 1, "Delete": 3, "Glob": 4, "Grep": 5, "Read": 8, "TodoWrite": 9, "Write": 12, "StrReplace": 12,
         "WebSearch": 18, "Task": 19, "WebFetch": 37}


def varint(number):
    out = bytearray()
    while number > 127:
        out.append(number & 127 | 128)
        number >>= 7
    out.append(number)
    return bytes(out)


def record(*fields):
    """A protobuf record of (number, value): a number, text, bytes, or None
    for a field that is not there."""
    out = b""
    for number, value in fields:
        if value is None:
            continue
        if isinstance(value, int):
            out += varint(number << 3) + varint(value)
        else:
            value = value.encode() if isinstance(value, str) else value
            out += varint(number << 3 | 2) + varint(len(value)) + value
    return out


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


class Store:
    def __init__(self, grok, session):
        self.session = session
        self.folder = os.path.join(grok, "agent-host", "sessions", session["id"])
        os.makedirs(self.folder, exist_ok=True)
        self.path = os.path.join(self.folder, "session.sqlite")
        self.db = sqlite3.connect(self.path)
        self.db.execute("pragma journal_mode=wal")
        for table in ("ItemTable", "cursorDiskKV"):
            self.db.execute("create table if not exists %s (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB)" % table)
        self.clock = session.get("at", 1790000000000)
        self.messages, self.turns, self.summaries = [], [], []
        self.root = ""

    def blob(self, value):
        name = hashlib.sha256(value).digest()
        key = "agentKv:blob:" + name.hex()
        if not self.db.execute("select 1 from cursorDiskKV where key=?", (key,)).fetchone():
            self.db.execute("insert into cursorDiskKV values (?,?)", (key, value))
        return name

    def message(self, value):
        self.messages.append(self.blob(compact(value).encode()))

    def save(self, turn, pending=None):
        """The turn as it is now and a root that names it."""
        turns = self.turns + [self.blob(turn)]
        self.root = self.blob(record(
            *[(1, name) for name in self.messages], (4, pending), *[(8, name) for name in turns],
            (9, "file://" + self.session["cwd"]), *[(13, name) for name in self.summaries])).hex()
        return turns

    def write(self):
        session = self.session
        self.message({"role": "system", "content": "You are a coding agent."})
        self.message({"role": "user", "content": "<user_info>\nOS Version: linux\nWorkspace Path: %s\n</user_info>" % session["cwd"]})
        for number, turn in enumerate(session["turns"]):
            last = number == len(session["turns"]) - 1
            self.turns = self.shell(turn) if "shell" in turn else self.agent(number, turn, session.get("running") if last else None)
        manifest = {"sessionId": session["id"], "origin": "host-native", "createdAtMs": session.get("at", 0),
                    "migratedBlobCount": 0, "manifestVersion": 1, "latestRootBlobIdHex": self.root}
        self.db.execute("insert into ItemTable values ('agentHost:sessionManifest',?)", (compact(manifest),))
        self.db.commit()
        meta = {"schemaVersion": 1, "sessionId": session["id"], "origin": "host-native",
                "createdAtMs": session.get("at", 0), "updatedAtMs": self.clock}
        if session.get("title"):
            meta["title"] = session["title"]
        meta.update({"isArchived": False, "workspacePaths": [session["cwd"]], "latestRootBlobIdHex": self.root})
        with open(os.path.join(self.folder, "meta.json"), "w") as f:
            f.write(compact(meta))
        if session.get("opened", True):
            with open(os.path.join(self.folder, "grok-last-active-at"), "w") as f:
                f.write(datetime.datetime.fromtimestamp(self.clock / 1000, datetime.timezone.utc).isoformat())
        if session.get("live"):
            # Closing the database would fold the journal into it.
            for end in ("-wal", "-shm"):
                shutil.copyfile(self.path + end, self.path + end + ".kept")
        self.db.execute("pragma wal_checkpoint(truncate)")
        self.db.close()
        for end in ("-wal", "-shm"):
            # The SQLite of macOS keeps them, Grok's own does not.
            if os.path.exists(self.path + end):
                os.remove(self.path + end)
        if session.get("live"):
            for end in ("-wal", "-shm"):
                os.replace(self.path + end + ".kept", self.path + end)
        return os.path.join(self.folder, "meta.json")

    def shell(self, turn):
        command = self.blob(record((1, turn["shell"])))
        output = self.blob(record((1, turn.get("stdout") or None), (2, turn.get("stderr") or None), (3, turn.get("code", 0))))
        self.clock += 1000
        return self.save(record((2, record((1, command), (2, output)))))

    def agent(self, number, turn, running):
        self.clock += 60000
        started, effort = self.clock, turn.get("effort", "default")
        uid = "%s-m%d" % (self.session["id"], number)
        images = record(*[(1, record((1, "image-%d" % at))) for at in range(turn.get("images", 0))])
        said = self.blob(record((1, turn["user"]), (2, uid), (3, images), (5, 1 if turn.get("simulated") else None),
                                (9, 3 if turn.get("simulated") else None), (25, started)))
        self.message({"role": "user", "content": [{"type": "text", "text": "<timestamp>today</timestamp>\n<user_query>\n%s\n</user_query>" % turn["user"]}]})
        steps, compacted = [], []

        def now(done=False):
            took = turn.get("ms") if done else None
            settled = None if took is None else record(
                (1, "run-%d" % number), (2, turn.get("outcome", 1)), (3, turn.get("words") or None), (9, started + took))
            state = 1 if took is None else 4 if turn.get("outcome") == 2 else 2
            kept = record((1, "prompt-%d" % number), (2, self.session.get("model", "grok-4.7-build")), (4, took), (5, settled),
                          (6, record((1, "reasoning"), (2, effort))), (6, record((1, "context"), (2, "200000"))))
            return record((1, record(
                (1, said), *[(2, step) for step in steps], (3, "request-%d" % number), (10, uid),
                (17, record((1, "run-%d" % number), (2, state), (3, started), (4, None if took is None else started + took))),
                (1000, kept), (1001, b"".join(varint(count) for count in compacted) or None))))

        self.save(now())
        for at, step in enumerate(turn.get("steps", [])):
            if turn.get("compacted", {}).get("after") == at:
                self.compact(turn["compacted"]["summary"])
                compacted.append(at)
            self.clock += 100
            began = self.clock
            self.clock += 400
            if "say" in step:
                steps.append(self.blob(record((1, record((1, step["say"]), (2, began), (3, self.clock))))))
                self.message({"role": "assistant", "content": [{"type": "text", "text": step["say"]}], "id": "%d-%d" % (number, at)})
            elif "think" in step:
                steps.append(self.blob(record((3, record((1, step["think"]), (2, 400), (3, began), (4, self.clock))))))
            else:
                call = step.get("id", "call_%d_%d" % (number, at))
                self.call(call, step)
                self.message({"role": "tool", "content": [{
                    "type": "tool-result", "toolCallId": call, "toolName": step["tool"], "result": step["result"],
                    "experimental_content": [{"type": "text", "text": step["result"]}]}], "id": call,
                    "providerOptions": {"cursor": {"highLevelToolCallResult": {"isError": bool(step.get("error"))}}}})
                first = next((value for value in step["args"].values() if isinstance(value, str)), "")
                steps.append(self.blob(record((2, record(
                    (TOOLS.get(step["tool"], 15), record((1, record((1, first))), (2, record((1, step["result"]))))),
                    (57, call), (59, began), (60, self.clock))))))
            self.save(now())
        if turn.get("compacted", {}).get("after", 0) >= max(len(steps), 1):
            self.compact(turn["compacted"]["summary"])
            compacted.append(len(steps))
        if running:
            return self.save(now(), self.call("call_running", running))
        return self.save(now(done=True))

    def call(self, call, step):
        message = {"role": "assistant", "content": [{"type": "tool-call", "toolCallId": call, "toolName": step["tool"], "args": step["args"]}]}
        self.message(message)
        return compact(message)

    def compact(self, summary):
        """The summary takes the place of the messages before it."""
        text = "[Previous conversation summary]: %s\n\n### Transcript location:\n   elsewhere" % summary
        self.summaries.append(self.blob(record(*[(1, name) for name in self.messages], (2, text))))
        self.messages = self.messages[:1]
        self.message({"role": "user", "content": text})


def write(grok, session):
    """Writes the session and returns the path of its meta.json."""
    return Store(grok, session).write()


if __name__ == "__main__":
    print(write(sys.argv[1], json.load(sys.stdin)))
