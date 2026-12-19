# Writes the made-up chat archive. Every name, date and message is invented.
import csv, os, sys
root = sys.argv[1]
chats = [
 # key, source, scope, domain, folder, created, updated, title, messages[(role, date, text)]
 ("tide-harbour", "claude-code", "cteic", "engineering", "tide-times", "2026-11-03T10:12:00Z", "2026-11-03T11:40:00Z", "Add the harbour list",
  [("user","2026-11-03T10:12:00Z","Read the harbour list from a file so a new port needs no build."),
   ("assistant","2026-11-03T10:13:10Z","I moved the list to `ports.toml` and read it at start.\n\n## What changed\n\n- `ports.toml` holds each harbour.\n- The build no longer embeds the list.")]),
 ("ledger-slow", "codex", "cteic", "engineering", "ledger-app", "2026-10-21T08:00:00Z", "2026-10-21T08:30:00Z", "Why the build is slow",
  [("user","2026-10-21T08:00:00Z","The ledger build takes four minutes. Why?"),
   ("assistant","2026-10-21T08:02:00Z","Most of the time is the test fixtures being rebuilt on every run.")]),
 ("spike-unknown", "claude-code", "unsure", "engineering", "old-spike", "2026-05-02T14:00:00Z", "2026-05-02T14:20:00Z", "Try a canvas renderer",
  [("user","2026-05-02T14:00:00Z","Sketch a canvas renderer for the chart."),
   ("assistant","2026-05-02T14:05:00Z","Here is a small renderer that draws bars on a canvas.")]),
 ("pricing-note", "claude", "cteic", "business", "", "2026-06-11T09:00:00Z", "2026-06-11T09:30:00Z", "Pricing tiers, first pass",
  [("user","2026-06-11T09:00:00Z","Draft three pricing tiers for a small tide app."),
   ("assistant","2026-06-11T09:01:00Z","Free, Harbour at 3 euro a month, and Fleet at 9 euro a month.")]),
 ("draught", "chatgpt-personal", "personal", "household", "", "2026-03-04T19:00:00Z", "2026-03-04T19:40:00Z", "Draught in the back bedroom",
  [("user","2026-03-04T19:00:00Z","There is a cold draught under the window in the back bedroom. What can I check before I call someone?"),
   ("assistant","2026-03-04T19:01:00Z","Start with the seal round the frame. Hold a lit incense stick along each edge on a windy day.")]),
 ("stretch-lost", "chatgpt-personal", "personal", "wellness", "", "2026-02-14T07:00:00Z", "2026-02-14T07:30:00Z", "Stretches after a long run",
  [("speaker-unknown","2026-02-14T07:00:00Z","Five stretches for after a long run, please."),
   ("speaker-unknown","2026-02-14T07:01:00Z","Calf stretch against a wall, hamstring on a step, quad standing, hip flexor lunge, and child's pose.")]),
 ("lease-clause", "chatgpt-personal", "personal", "legal", "", "2026-04-09T20:00:00Z", "2026-04-09T20:15:00Z", "What a break clause means",
  [("user","2026-04-09T20:00:00Z","What does a break clause in a made-up lease mean?"),
   ("assistant","2026-04-09T20:02:00Z","It lets either side end the lease early on the date and notice it names.")]),
 ("client-report", "chatgpt-business", "client", "engineering", "", "2026-07-15T13:00:00Z", "2026-07-15T13:45:00Z", "Report layout for a customer",
  [("user","2026-07-15T13:00:00Z","Lay out a weekly report for a made-up customer."),
   ("assistant","2026-07-15T13:02:00Z","A summary line, three charts and a table of open items.")]),
 ("client-in-repo", "chatgpt-business", "client", "engineering", "tide-times", "2026-07-16T10:00:00Z", "2026-07-16T10:10:00Z", "Port the customer's parser",
  [("user","2026-07-16T10:00:00Z","Port a made-up customer's date parser."),
   ("assistant","2026-07-16T10:03:00Z","Here is the parser with the same rules.")]),
 ("noise-test", "claude", "noise", "other", "", "2026-01-20T12:00:00Z", "2026-01-20T12:01:00Z", "test",
  [("user","2026-01-20T12:00:00Z","test"),("assistant","2026-01-20T12:00:05Z","Hello! How can I help?")]),
 ("cv-summary", "claude", "personal", "career", "", "2026-09-01T18:00:00Z", "2026-09-01T18:20:00Z", "A shorter summary for a made-up CV",
  [("user","2026-09-01T18:00:00Z","Shorten this made-up CV summary to two lines."),
   ("assistant","2026-09-01T18:01:00Z","Engineer who ships small tools quickly. Ten years of building and testing apps.")]),
 ("hobby-code", "claude", "personal", "engineering", "", "2026-08-08T21:00:00Z", "2026-08-08T21:30:00Z", "A script to rename photos",
  [("user","2026-08-08T21:00:00Z","Write a script that renames photos by the date taken."),
   ("assistant","2026-08-08T21:02:00Z","Here is a short script that reads each photo's date and renames it.")]),
 ("course-plan", "claude", "personal", "education", "", "2026-09-20T09:00:00Z", "2026-09-20T09:40:00Z", "Plan for an evening course",
  [("user","2026-09-20T09:00:00Z","Plan ten weeks of an evening statistics course."),
   ("assistant","2026-09-20T09:02:00Z","Week one covers averages, week two spread, and so on to testing in week ten.")]),
 ("career-in-repo", "claude-code", "personal", "career", "tide-times", "2026-11-10T20:00:00Z", "2026-11-10T20:30:00Z", "Write up the tide app for a portfolio",
  [("user","2026-11-10T20:00:00Z","Write a portfolio paragraph about the tide app."),
   ("assistant","2026-11-10T20:02:00Z","The tide app shows the next high water for each harbour.")]),
 ("alias", "claude", "cteic", "engineering", "Tide Times", "2026-09-30T11:00:00Z", "2026-09-30T11:20:00Z", "Names for the app, \"short\", and why",
  [("user","2026-09-30T11:00:00Z","Suggest short names for the tide app, with a reason each."),
   ("assistant","2026-09-30T11:01:00Z","High Water, because it says what it shows. Slack Tide, because it is calm.")]),
]
os.makedirs(root, exist_ok=True)
rows = []
for n, (key, source, scope, domain, folder, created, updated, title, msgs) in enumerate(chats):
    ident = f"{key}-{n:04d}-made-up"
    rel = f"chats/{source}/{created[:7]}/{key}.md"
    os.makedirs(os.path.join(root, os.path.dirname(rel)), exist_ok=True)
    with open(os.path.join(root, rel), "w") as f:
        f.write("---\n")
        f.write(f"title: {title!r}\n".replace("'", '"') if '"' not in title else f"title: '{title}'\n")
        f.write(f"source: {source}\nid: {ident}\ncreated: {created}\nupdated: {updated}\nfolder: {folder}\n---\n")
        for role, date, text in msgs:
            f.write(f"\n## {role} {date}\n\n{text}\n")
    rows.append([created, updated, source, len(msgs), title, folder, scope, domain, ident, rel])
with open(os.path.join(root, "index.csv"), "w", newline="") as f:
    w = csv.writer(f)
    w.writerow(["created","updated","source","messages","title","folder","scope","domain","id","path"])
    w.writerows(rows)
with open(os.path.join(root, "README.md"), "w") as f:
    f.write("""# Made-up chat archive

A small archive in the shape of the real one, for tests, pictures and
demos. Every name, date and message here is invented. No test or picture
reads the real archive.

- `index.csv`: one row a chat, with `created, updated, source, messages,
  title, folder, scope, domain, id, path`.
- `chats/<source>/<yyyy-mm>/<name>.md`: front matter, then one `## <role>
  <date>` section a message. A role is `user`, `assistant` or
  `speaker-unknown`.

There is no `chats.sqlite` here: the importer does not read it.

`scripts/make-chat-archive.py <folder>` writes this folder again.
""")
print(len(rows))
