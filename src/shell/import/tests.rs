//! Every test here reads the made-up archive in `tests/fixtures`, or a
//! copy of it in a temporary folder. None reads the real archive.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::archive::{self, Row, parse_csv};
use super::place::{Rules, Subject};
use super::run::{self, Report, chat_id};
use super::*;
use crate::chat::transcript::Item;
use crate::shell::history;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/chat-archive")
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("krang-import-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The made-up Mac: two repos, an alias, and a sources folder.
fn rules() -> Rules {
    let projects = [
        ("tide-times", "/made-up/src/tide-times/main"),
        ("ledger-app", "/made-up/src/ledger-app"),
    ];
    Rules {
        projects: projects
            .iter()
            .map(|(name, path)| (name.to_string(), path.to_string()))
            .collect(),
        aliases: BTreeMap::from([(String::from("Tide Times"), String::from("tide-times"))]),
        sources: PathBuf::from("/made-up/sources"),
        held: Default::default(),
        subjects: Vec::new(),
    }
}

#[test]
fn dates_are_read_as_the_archive_writes_them() {
    assert_eq!(parse_time("1970-01-01"), Some(0));
    assert_eq!(parse_time("2026-03-04T19:00:00Z"), Some(1_772_650_800));
    assert_eq!(parse_time("2026-03-04 19:00:00"), Some(1_772_650_800));
    assert_eq!(parse_time("2026-03-04T20:00:00+01:00"), Some(1_772_650_800));
    assert_eq!(parse_time("2026-03-04T19:00:00.123Z"), Some(1_772_650_800));
    assert_eq!(parse_time("2026-03-04T19:00Z"), Some(1_772_650_800));
    assert_eq!(parse_time("4 March"), None);
    assert_eq!(parse_time("2026-13-01"), None);
    assert_eq!(month_year(1_772_650_800), "Mar 2026");
    assert_eq!(day_month_year(1_772_650_800), "4 Mar 2026");
    assert_eq!(
        imported_from(Source::ChatgptPersonal, 1_772_650_800),
        "Imported from ChatGPT, Mar 2026"
    );
}

#[test]
fn csv_cells_may_hold_commas_quotes_and_line_breaks() {
    let rows = parse_csv("a,b,c\r\n\"one, two\",\"say \"\"hi\"\"\",\"line\nbreak\"\n,,\n");
    assert_eq!(
        rows,
        [
            vec!["a", "b", "c"],
            vec!["one, two", "say \"hi\"", "line\nbreak"],
            vec!["", "", ""],
        ]
    );
}

#[test]
fn a_heading_inside_a_reply_stays_in_the_reply() {
    let text = "---\ntitle: x\n---\n\n## user 2026-11-03T10:12:00Z\n\nAsk.\n\n\
        ## assistant 2026-11-03T10:13:10Z\n\nDone.\n\n## What changed\n\n- a file\n\n\
        ## speaker-unknown 2026-11-03\n\nLost.\n";
    let items = archive::messages(text);
    assert_eq!(items.len(), 3);
    assert_eq!(
        items[0],
        Item::User {
            text: String::from("Ask.")
        }
    );
    let Item::Assistant { text, .. } = &items[1] else {
        panic!("not a reply: {:?}", items[1]);
    };
    assert_eq!(text, "Done.\n\n## What changed\n\n- a file");
    let Item::Note { text } = &items[2] else {
        panic!("not a note: {:?}", items[2]);
    };
    assert_eq!(text, "Speaker not recorded\n\nLost.");
}

#[test]
fn every_fixture_chat_is_read() {
    let read = archive::read(&fixture()).unwrap();
    assert_eq!(read.skipped, Vec::<String>::new());
    assert_eq!(read.chats.len(), 15);
    let alias = read
        .chats
        .iter()
        .find(|chat| chat.row.folder == "Tide Times")
        .unwrap();
    assert_eq!(alias.row.title, "Names for the app, \"short\", and why");
}

#[test]
fn a_row_that_points_outside_the_archive_is_skipped() {
    let root = temp("outside");
    std::fs::write(
        root.join("index.csv"),
        "created,updated,source,title,folder,scope,domain,id,path\n\
         2026-01-01,2026-01-01,claude,Escape,,cteic,other,a1,../secret.md\n\
         2026-01-01,2026-01-01,claude,Gone,,cteic,other,a2,chats/gone.md\n\
         2026-01-01,2026-01-01,myspace,Odd,,cteic,other,a3,chats/odd.md\n",
    )
    .unwrap();
    let read = archive::read(&root).unwrap();
    assert!(read.chats.is_empty());
    assert_eq!(read.skipped.len(), 3);
    assert!(read.skipped[0].contains("not a file inside the archive"));
    let _ = std::fs::remove_dir_all(&root);
}

fn row(scope: &str, domain: &str, folder: &str) -> Row {
    Row {
        scope: scope.into(),
        domain: domain.into(),
        folder: folder.into(),
        ..Row::default()
    }
}

#[test]
fn each_rule_places_a_chat() {
    let rules = rules();
    let place = |scope, domain, folder| rules.place(&row(scope, domain, folder), "");
    // 1. Noise goes to the Archive, hidden.
    let noise = place("noise", "other", "tide-times");
    assert_eq!((noise.project.as_str(), noise.noise), (ARCHIVE, true));
    // 2. A client chat never lands in a project, even one its folder names.
    let client = place("client", "engineering", "tide-times");
    assert_eq!(client.project, ARCHIVE);
    assert!(!client.local_only, "client chats may use hosted models");
    // 3. A folder names a project, by alias or by name in any case.
    let repo = place("cteic", "engineering", "Ledger-App");
    assert_eq!(repo.project, "ledger-app");
    assert_eq!(repo.directory.as_deref(), Some("/made-up/src/ledger-app"));
    assert_eq!(
        place("cteic", "engineering", "Tide Times").project,
        "tide-times"
    );
    // 5. A personal domain goes to its folder, held to this Mac.
    let home = place("personal", "household", "");
    assert_eq!(home.project, "household");
    assert_eq!(
        home.directory.as_deref(),
        Some("/made-up/sources/household")
    );
    assert!(home.local_only);
    assert!(place("personal", "education", "").local_only);
    // 6. Anything else is the Archive.
    assert_eq!(place("unsure", "engineering", "old-spike").project, ARCHIVE);
    assert_eq!(place("cteic", "business", "").project, ARCHIVE);
    let hobby = place("personal", "engineering", "");
    assert_eq!((hobby.project.as_str(), hobby.local_only), (ARCHIVE, false));
}

#[test]
fn a_personal_chat_in_a_held_domain_is_held_wherever_it_lands() {
    let rules = rules();
    let in_repo = rules.place(&row("personal", "career", "tide-times"), "");
    assert_eq!(in_repo.project, "tide-times");
    assert!(in_repo.local_only);
    let in_archive = rules.place(&row("personal", "legal", "old-spike"), "");
    assert!(in_archive.local_only);
    // A project of a held rail group holds its chats too.
    let mut held = rules.clone();
    held.held.insert(String::from("ledger-app"));
    assert!(
        held.place(&row("cteic", "engineering", "ledger-app"), "")
            .local_only
    );
}

/// [`rules`], with two subjects.
fn sorted() -> Rules {
    Rules {
        subjects: vec![
            Subject::new("wellness", "fitness", &["Gym", "long run"]),
            Subject::new("education", "guitar", &["guitar"]),
        ],
        ..rules()
    }
}

#[test]
fn a_subject_takes_chats_from_its_own_domain_and_the_unsorted() {
    let rules = sorted();
    let place = |scope: &str, domain: &str, title: &str, first: &str| {
        let row = Row {
            title: title.into(),
            ..row(scope, domain, "")
        };
        rules.place(&row, first)
    };
    // By the title, in any case, and held because its domain is.
    let gym = place("personal", "wellness", "A GYM plan", "");
    assert_eq!(gym.project, "fitness");
    assert_eq!(
        gym.directory.as_deref(),
        Some("/made-up/sources/wellness/fitness")
    );
    assert!(gym.local_only);
    // By the first message, and from a chat with no domain of its own.
    let chords = place("personal", "other", "Chords", "Which guitar chords first?");
    assert_eq!(chords.project, "guitar");
    assert!(chords.local_only, "education is held");
    // Whole words, in order.
    for title in ["Gymnastics", "A long way to run"] {
        assert_eq!(place("personal", "wellness", title, "").project, "wellness");
    }
    // Not from another domain, another scope, or far down a long paste.
    assert_eq!(
        place("personal", "legal", "Gym contract", "").project,
        "legal"
    );
    assert_eq!(place("cteic", "other", "Gym app", "").project, ARCHIVE);
    assert!(place("noise", "other", "Gym", "").noise);
    let paste = format!("{} gym", "x ".repeat(400));
    assert_eq!(
        place("personal", "wellness", "Notes", &paste).project,
        "wellness"
    );
    // A folder that names a project comes first.
    let repo = Row {
        title: String::from("Gym"),
        ..row("personal", "wellness", "tide-times")
    };
    assert_eq!(rules.place(&repo, "").project, "tide-times");
}

#[test]
fn a_second_import_moves_old_chats_to_a_new_subject() {
    let work = temp("subjects");
    let state = work.join("state");
    run::import(&state, &fixture(), &rules()).unwrap();
    let moved = run::import(&state, &fixture(), &sorted()).unwrap();
    assert_eq!((moved.added, moved.updated, moved.same), (0, 1, 14));
    assert!(history::list_for(&state, "wellness").is_empty());
    let fitness = history::list_for(&state, "fitness");
    assert_eq!(fitness.len(), 1);
    assert_eq!(fitness[0].title, "Stretches after a long run");
    let kept = history::load(&state, &fitness[0].id).unwrap();
    assert!(kept.local_only);
    let again = run::import(&state, &fixture(), &sorted()).unwrap();
    assert_eq!((again.added, again.updated, again.same), (0, 0, 15));
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn ids_are_the_same_on_every_import_and_always_valid() {
    let origin = |id: &str| Origin {
        source: Source::Claude,
        id: id.into(),
        path: String::new(),
        noise: false,
        began: 0,
    };
    assert_eq!(chat_id(&origin("abc-123")), "imp-claude-abc-123");
    let odd = chat_id(&origin("a/b c"));
    assert_eq!(odd, chat_id(&origin("a/b c")));
    assert!(history::valid_id(&odd));
    assert!(history::valid_id(&chat_id(&origin(&"x".repeat(200)))));
}

/// Every file in a folder, by its path, with its bytes.
fn contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn copy(from: &Path, to: &Path) {
    for (path, bytes) in contents(from) {
        let target = to.join(path.strip_prefix(from).unwrap());
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, bytes).unwrap();
    }
}

fn set_read_only(root: &Path, read_only: bool) {
    use std::os::unix::fs::PermissionsExt;
    let mut all: Vec<PathBuf> = contents(root).into_keys().collect();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
                all.push(entry.path());
            }
        }
    }
    all.push(root.to_path_buf());
    for path in all {
        let mode = match (path.is_dir(), read_only) {
            (true, true) => 0o555,
            (true, false) => 0o755,
            (false, true) => 0o444,
            (false, false) => 0o644,
        };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[test]
fn importing_twice_adds_nothing_and_never_writes_the_archive() {
    let work = temp("twice");
    let archive = work.join("archive");
    let state = work.join("state");
    copy(&fixture(), &archive);
    set_read_only(&archive, true);
    let before = contents(&archive);

    let first = run::import(&state, &archive, &rules()).unwrap();
    let mut projects: Vec<&str> = first.projects.iter().map(String::as_str).collect();
    projects.sort_unstable();
    assert_eq!(
        projects,
        [
            "career",
            "education",
            "household",
            "ledger-app",
            "legal",
            "tide-times",
            "wellness"
        ]
    );
    assert_eq!(
        (first.added, first.archive, first.noise, first.held),
        (15, 5, 1, 6)
    );
    assert_eq!(
        first.summary(),
        "15 chats: 9 in 7 projects, 5 in Archive, 1 hidden as noise. 15 new."
    );

    let kept = contents(&history::chats_dir(&state));
    let second = run::import(&state, &archive, &rules()).unwrap();
    assert_eq!((second.added, second.updated, second.same), (0, 0, 15));
    assert!(second.summary().ends_with("Nothing new."));
    assert_eq!(
        kept,
        contents(&history::chats_dir(&state)),
        "a second import wrote"
    );
    assert_eq!(before, contents(&archive), "the archive changed");

    history::reindex(&state);
    let listed = history::list(&state);
    assert_eq!(listed.len(), 15);
    assert!(listed.iter().all(|entry| entry.origin.is_some()));
    assert_eq!(listed.iter().filter(|entry| entry.noise()).count(), 1);
    set_read_only(&archive, false);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn an_imported_chat_is_kept_as_imported_when_its_pane_saves_it() {
    let work = temp("kept");
    let state = work.join("state");
    run::import(&state, &fixture(), &rules()).unwrap();
    let id = history::list(&state)
        .into_iter()
        .find(|entry| entry.title == "Draught in the back bedroom")
        .unwrap()
        .id;
    let kept = history::load(&state, &id).unwrap();
    assert!(kept.local_only);
    assert_eq!(kept.project.as_deref(), Some("household"));
    let mut changed = kept.clone();
    changed.project = None;
    changed.local_only = false;
    changed.transcript.items.push(Item::User {
        text: String::from("one more"),
    });
    let written = history::save(&state, &changed).unwrap().unwrap();
    assert_eq!(written, kept);
    assert_eq!(history::load(&state, &id).unwrap(), kept);
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn an_archive_that_holds_the_state_folder_is_refused() {
    let work = temp("inside");
    let archive = work.join("archive");
    copy(&fixture(), &archive);
    let state = archive.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let refused = run::import(&state, &archive, &rules()).unwrap_err();
    assert!(refused.contains("never written"), "{refused}");
    assert!(!history::chats_dir(&state).exists());
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
fn a_report_says_what_changed() {
    let report = Report {
        added: 1,
        updated: 2,
        same: 3,
        archive: 1,
        noise: 0,
        held: 0,
        projects: ["a".to_string()].into(),
        skipped: vec![String::from("x")],
    };
    assert_eq!(
        report.summary(),
        "6 chats: 5 in 1 project, 1 in Archive, 0 hidden as noise. 1 new, 2 changed. 1 chat could not be read."
    );
}
