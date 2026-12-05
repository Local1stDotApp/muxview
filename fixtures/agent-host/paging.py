#!/usr/bin/env python3
"""Writes a long Claude Code session and many short ones into ./home, for the
paging walk, and one of pasted photos whose read end is short.

The long log reads like a real one of a few weeks: about 120 MB, most of it
base64 screenshots and Claude Code's request dumps, which the session screen
never shows. A phrase near its start and one near its end are what the walk
searches for. Prints `<path> <unix time>` per log for the caller to set times.
"""
import base64
import json
import os
import random
import sys
import time
import uuid

out = sys.argv[1] if len(sys.argv) > 1 else "home"
root = os.path.join(out, ".claude", "projects")
now = int(time.time())
rng = random.Random(7)

LONG_ID = "5e1d0c4b-7a2f-4c3e-9b8a-0f1e2d3c4b5a"
LONG_CWD = "/home/xfiles/code/lighthouse"
TURNS = 1200


def encoded(path):
    return "".join(c if c.isalnum() else "-" for c in path)


def dump(obj):
    return json.dumps(obj, separators=(",", ":"), ensure_ascii=False) + "\n"


def long_log(path):
    image = base64.b64encode(rng.randbytes(180_000)).decode()
    with open(path, "w") as f:
        f.write(dump({"type": "permission-mode", "permissionMode": "default", "sessionId": LONG_ID}))
        for turn in range(TURNS):
            base = {"cwd": LONG_CWD, "sessionId": LONG_ID, "gitBranch": "main", "uuid": str(uuid.uuid4())}
            typed = {"origin": {"kind": "human"}, "promptSource": "typed", "turnOrigin": "human"}
            if turn == 2:
                ask = "Step 3: read the lighthouse keeper's logbook and list every storm it mentions."
            elif turn == TURNS - 3:
                ask = "Step %d: 历史记录能不能支持分页加载，回复能不能分段显示？" % (turn + 1)
            else:
                ask = "Step %d: check the beacon timing for harbour sector %d." % (turn + 1, turn % 17)
            content = ask
            if turn % 3 == 0:
                # A pasted screenshot, as Claude Code logs it.
                content = [{"type": "text", "text": ask}, {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": image}}]
            f.write(dump({"type": "user", "message": {"role": "user", "content": content}, **typed, **base}))
            f.write(dump({"type": "api-request-blob", "sessionId": LONG_ID, "hash": "%064x" % turn,
                          "message": {"role": "user", "content": [{"type": "text", "text": ("system prompt and tools " * 900)[:20000]}]}}))
            f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [
                {"type": "thinking", "thinking": "", "signature": base64.b64encode(rng.randbytes(600)).decode()},
                {"type": "tool_use", "id": "toolu_%d" % turn, "name": "Bash", "input": {"command": "beacon-timing --sector %d" % (turn % 17)}},
            ]}, **base}))
            f.write(dump({"type": "user", "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "toolu_%d" % turn, "content": "sector %d: 4.0 s period, in spec" % (turn % 17)}]},
                "toolUseResult": {"stdout": "sector %d: 4.0 s period, in spec" % (turn % 17), "stderr": ""}, **base}))
            answer = "Sector %d keeps a 4.0 s period, inside the spec. Turn %d of the check is done." % (turn % 17, turn + 1)
            if turn == 2:
                answer = "The logbook names three storms: the October gale, the ice storm of 1911 and the spring squall."
            if turn == TURNS - 1:
                answer = "All sectors are checked. This is the latest answer in the session."
            f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": answer}]}, **base}))
            if turn % 50 == 0:
                f.write(dump({"type": "ai-title", "aiTitle": "Long lighthouse session", "sessionId": LONG_ID}))
        f.write(dump({"type": "ai-title", "aiTitle": "Long lighthouse session", "sessionId": LONG_ID}))
        f.write(dump({"type": "last-prompt", "lastPrompt": "Step %d" % TURNS, "sessionId": LONG_ID}))


folder = os.path.join(root, encoded(LONG_CWD))
os.makedirs(folder, exist_ok=True)
path = os.path.join(folder, LONG_ID + ".jsonl")
long_log(path)
print("%s %d" % (os.path.relpath(path, out), now - 30))

# A session whose only mention of a phrase is far down a tool's output
# (a search for 危险 opened a session where Find found nothing: the
# screen cut outputs short). Outputs now open in full, so
# search lists it and Find opens the output at line 101 of 121.
tool_cwd = "/home/xfiles/code/pilot"
tool_id = "7a7a0000-1111-4222-8333-000000000001"
folder = os.path.join(root, encoded(tool_cwd))
os.makedirs(folder, exist_ok=True)
path = os.path.join(folder, tool_id + ".jsonl")
with open(path, "w") as f:
    base = {"cwd": tool_cwd, "sessionId": tool_id, "gitBranch": "main"}
    notes = "\n".join(["note %d: tide table checked" % n for n in range(100)] + ["harbour pilot handbook, chapter 9"]
                      + ["appendix %d: buoy list" % n for n in range(20)])
    f.write(dump({"type": "user", "origin": {"kind": "human"}, "message": {"role": "user", "content": "Read the pilot notes."}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_p", "name": "Read", "input": {"file_path": "notes.txt"}}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_p", "content": notes}]}, "uuid": str(uuid.uuid4()), **base}))
    # A long command: its row shows two lines, a tap on it the whole script.
    script = "\n".join(["set -e", "cd /srv/harbour"] + ["echo 'tide gauge %d ok'" % n for n in range(1, 24)]
                       + ["grep -c buoy notes.txt", "echo 'lighthouse keeper roster updated'"])
    f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_s", "name": "Bash", "input": {"command": script, "description": "Check the gauges"}}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_s", "content": "20"}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "The notes are read."}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "ai-title", "aiTitle": "Tool output only", "sessionId": tool_id}))
print("%s %d" % (os.path.relpath(path, out), now - 3600))

# A session of pasted photos (opened at its end, swiped up, it landed at
# the top): its last 1 MB holds two short turns, so
# the end is within a screen of the row that reads the stretch before, and a
# swipe at the bottom reads it while the finger is still down.
photo_cwd = "/home/xfiles/code/harbour"
photo_id = "7b7b0000-1111-4222-8333-000000000002"
folder = os.path.join(root, encoded(photo_cwd))
os.makedirs(folder, exist_ok=True)
path = os.path.join(folder, photo_id + ".jsonl")
photo = base64.b64encode(rng.randbytes(420_000)).decode()
with open(path, "w") as f:
    base = {"cwd": photo_cwd, "sessionId": photo_id, "gitBranch": "main"}
    for shot in range(1, 41):
        typed = {"origin": {"kind": "human"}, "promptSource": "typed", "turnOrigin": "human"}
        ask = "Photo %d: does the harbour light match the chart?" % shot
        content = [{"type": "text", "text": ask}, {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": photo}}]
        f.write(dump({"type": "user", "message": {"role": "user", "content": content}, "uuid": str(uuid.uuid4()), **typed, **base}))
        answer = "Photo %d matches: the light shows white over the fairway and red over the shoals." % shot
        if shot == 40:
            answer = "Photo 40 matches too. This is the last photo answer."
        f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": answer}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "ai-title", "aiTitle": "Harbour photo check", "sessionId": photo_id}))
print("%s %d" % (os.path.relpath(path, out), now - 600))

# A research run (a running session opened on "Nothing recorded yet"): compacted, then two megabytes of thoughts and
# tool calls with nothing said. The last 1 MB, which the screen reads
# first, holds no message; what it holds shows, and the reader scrolls up
# to the compaction and the prompt before it.
research_cwd = "/home/xfiles/code/research"
research_id = "7c7c0000-1111-4222-8333-000000000003"
folder = os.path.join(root, encoded(research_cwd))
os.makedirs(folder, exist_ok=True)
path = os.path.join(folder, research_id + ".jsonl")
with open(path, "w") as f:
    base = {"cwd": research_cwd, "sessionId": research_id, "gitBranch": "main"}
    typed = {"origin": {"kind": "human"}, "promptSource": "typed", "turnOrigin": "human"}
    f.write(dump({"type": "user", "message": {"role": "user", "content": "Which harbour lights changed this year?"}, "uuid": str(uuid.uuid4()), **typed, **base}))
    f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "Three lights changed their character this year."}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "user", "message": {"role": "user", "content": "Research run: check every light list against the chart and cite each source."}, "uuid": str(uuid.uuid4()), **typed, **base}))
    f.write(dump({"type": "system", "subtype": "compact_boundary", "content": "Conversation compacted", "compactMetadata": {"trigger": "auto", "preTokens": 249046}, **base}))
    f.write(dump({"type": "user", "isCompactSummary": True, "isVisibleInTranscriptOnly": True, "message": {"role": "user", "content": "This session is being continued from a previous conversation that ran out of context.\n\nSummary:\nThe owner asked for every light list to be checked against the chart."}, "uuid": str(uuid.uuid4()), **base}))
    listing = "\n".join("light %d: Fl W 4s 12m 9M, unchanged" % n for n in range(1, 900))
    for step in range(1, 61):
        f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "thinking", "thinking": "Step %d: compare light list %d with the chart." % (step, step), "signature": base64.b64encode(rng.randbytes(300)).decode()}]},
            "uuid": str(uuid.uuid4()), **base}))
        f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_r%d" % step, "name": "Bash", "input": {"command": "fetch-light-list --source %d" % step}}]},
            "uuid": str(uuid.uuid4()), **base}))
        f.write(dump({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_r%d" % step, "content": listing}]}, "uuid": str(uuid.uuid4()), **base}))
    f.write(dump({"type": "ai-title", "aiTitle": "Research run", "sessionId": research_id}))
print("%s %d" % (os.path.relpath(path, out), now - 120))

# Short sessions, an hour apart, more than a page of the list.
short_cwd = "/home/xfiles/code/paging"
folder = os.path.join(root, encoded(short_cwd))
os.makedirs(folder, exist_ok=True)
for index in range(1, 131):
    sid = "6f00%04d-1111-4222-8333-%012d" % (index, index)
    path = os.path.join(folder, sid + ".jsonl")
    title = "Paging check %03d" % index
    with open(path, "w") as f:
        base = {"cwd": short_cwd, "sessionId": sid, "gitBranch": "main"}
        f.write(dump({"type": "user", "message": {"role": "user", "content": "Run paging check %d." % index}, "uuid": str(uuid.uuid4()), **base}))
        f.write(dump({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "Check %d passed." % index}]}, "uuid": str(uuid.uuid4()), **base}))
        f.write(dump({"type": "ai-title", "aiTitle": title, "sessionId": sid}))
    print("%s %d" % (os.path.relpath(path, out), now - 86400 * 3 - index * 3600))
