"""Writes the record of a review of pull request 41 that was begun before its
last lines were pushed, as `src/review/marks.rs` would have left it.

  begun.py <diff> <file viewed> <folder>
"""
import json
import pathlib
import sys


def number(*parts):
    """`print` in `src/review/words.rs`: FNV-1a, with a mark after each part."""
    value = 0xCBF29CE484222325
    for part in parts:
        for byte in part.encode() + b"\xff":
            value = (value ^ byte) * 0x100000001B3 % 2**64
    return value


diff, viewed, folder = sys.argv[1:]
text = pathlib.Path(diff).read_text()
own = next(part for part in text.split("diff --git ") if part.startswith(f"a/{viewed} "))
body = own[own.index("\n@@") :].splitlines()
changed = [line for line in body if line[:1] in ("+", "-")]
lines = [number(line[0], line[1:], "\0") for line in changed]
record = {
    "subject": {"pull": ["cteic/demo-api", 41]},
    "seen": {viewed: {"print": 0, "lines": lines[: len(lines) * 2 // 3]}},
}
name = f"pull-demo-api-41-{number('pull', 'cteic/demo-api', '41'):016x}.json"
pathlib.Path(folder, name).write_text(json.dumps(record))
