"""Writes made-up chats into a state folder's history, for the search demo.

    python3 scripts/demos/chats.py <state folder> <now> <home>

Nothing here is real: the projects, agents and words are all made up.
"""

import json
import os
import sys

DAY = 86_400

LONG = [
    ("Read the March timesheets into the report", "Done: 212 rows read, 9 skipped."),
    ("Which nine were skipped?", "Rows 14, 40 and 77 have three columns. The other six are missing a date."),
    ("Show me row 14", "`Ada,2026-03-02,7.5`: the end date is missing, so the row has three columns."),
    ("Leave those three for now", "They stay skipped. The report says how many at its foot."),
    ("What does the report print at its foot?", "The number of rows read, kept and skipped, and the hours."),
    ("Why are rows with a blank date dropped?", "`in_range` treats a blank date as out of order, so the row is skipped before the report sees it. The fix is to let a date be absent, and to check the order only when both are there."),
    ("Make that change", "Done. Six rows come back, and the totals rise by 41.5 hours."),
    ("Run the tests", "All 18 pass, with a new one for a row with no end date."),
    ("Write the commit message", "Keep rows with a blank date in the March import."),
]

CHATS = [
    ("Blank dates on import", "demo-api", "claude", 2, LONG),
    ("Draw the tide curve", "tide-times", "codex", 5, [
        ("The tide table has a blank date on the 31st",
         "The source skips the 31st in short months. The curve joins the 30th to the 1st."),
    ]),
    ("Round the hours", "demo-api", "claude", 1, [
        ("Where are the hours rounded?", "Only where they are printed, to one decimal place."),
    ]),
    ("Parse dates in the ledger", "ledger-app", "gemini", 24, [
        ("Accept 2/3/26 as a date", "It reads as the 2nd of March. A blank date is kept as none, never as today."),
    ]),
    ("Payroll for March", "ledger-app", "local", 3, [
        ("Check the payroll rows with a blank date", "Four rows. Their totals are not shown here."),
    ]),
]


def main():
    state, now, home = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    chats = os.path.join(state, "chats")
    os.makedirs(chats, exist_ok=True)
    for number, (title, project, agent, days, turns) in enumerate(CHATS):
        items = []
        for said, reply in turns:
            items.append({"kind": "user", "text": said})
            items.append({"kind": "assistant", "text": reply})
        at = now - days * DAY
        chat = {
            "id": f"demo-search-{number}", "title": title, "named": True, "agent": agent,
            "directory": f"{home}/src/{project}", "project": project, "trusted": True,
            "local_only": agent == "local", "created": at, "updated": at, "turns": len(turns),
            "transcript": {"session_id": None, "status": "idle", "items": items},
        }
        with open(os.path.join(chats, f"demo-search-{number}.json"), "w") as out:
            json.dump(chat, out)


main()
