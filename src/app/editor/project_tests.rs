//! The editor pane on a project: its list, reading first, and the switch
//! to editing. Each test lays the pane out with no window and clicks it.

use iced_test::simulator;

use super::*;

const PANE: u64 = 3;

struct Fixture {
    pane: EditorPane,
    index: Index,
}

/// A pane on a made-up project of four documents and a private one.
fn project(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("krang-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (path, text) in [
        ("PLAN.md", "Light the [steps](docs/steps.md) first.\n"),
        ("docs/adr/0001-relay.md", "One relay for each lamp.\n"),
        ("docs/steps.md", "Three steps are under water.\n"),
        ("docs/report.html", "<h1>Report</h1>\n"),
        ("docs/secrets.md", "made up\n"),
        ("src/lamp.rs", "fn lamp() {}\n"),
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let root = std::fs::canonicalize(root).unwrap();
    let index = Index::open_project(&root, "");
    let mut pane = EditorPane::new(root, EditorMode::Preview);
    pane.sync_tree(&index);
    Fixture { pane, index }
}

impl Fixture {
    fn shows(&self, words: &str) -> bool {
        let view = self.pane.view(PANE, Some(&self.index), Mode::Light, true);
        simulator(view).find(words).is_ok()
    }

    fn click(&mut self, words: &str) {
        let view = self.pane.view(PANE, Some(&self.index), Mode::Light, true);
        let mut ui = simulator(view);
        assert!(ui.click(words).is_ok(), "nothing to click reads {words:?}");
        for message in ui.into_messages().collect::<Vec<_>>() {
            if let Message::Editor(PANE, message) = message {
                let _ = self.pane.update(PANE, message, Some(&self.index));
            }
        }
    }
}

#[test]
fn the_list_groups_the_documents_and_names_no_private_one() {
    let mut fixture = project("list");
    for words in [
        "4 documents, 1 private hidden",
        "▾ Plans",
        "PLAN",
        "▾ Decisions",
        "0001-relay",
        "▾ Other",
        "report.html",
        "Choose a document from the list, or press Cmd+O.",
    ] {
        assert!(fixture.shows(words), "the pane does not show {words:?}");
    }
    assert!(!fixture.shows("secrets") && !fixture.shows("▾ Handoffs"));
    fixture.click("▾ Decisions");
    assert!(fixture.shows("▸ Decisions") && !fixture.shows("0001-relay"));
}

#[test]
fn settings_change_the_groups_and_a_typo_is_said() {
    let mut fixture = project("settings");
    let root = fixture.pane.root.clone();
    fixture.index = Index::open_project(&root, "[documents]\nplans = [\"steps\"]\n");
    let shelf = fixture.index.shelf.as_ref().unwrap();
    let plans: Vec<&str> = shelf
        .documents
        .iter()
        .filter(|document| document.group == crate::documents::rules::Group::Plans)
        .map(|document| document.path.as_str())
        .collect();
    assert_eq!(plans, ["PLAN.md", "docs/steps.md"]);
    fixture.index = Index::open_project(&root, "[documents]\nplan = [\"steps\"]\n");
    let why = "unknown field `plan`, expected one of `plans`, `decisions`, `handoffs`, `evidence`, `other`, `skip`";
    assert!(fixture.shows(&format!("[documents] in settings.toml was not used: {why}")));
}

#[test]
fn a_document_opens_rendered_and_one_press_edits_it_and_goes_back() {
    let mut fixture = project("read");
    fixture.click("steps");
    assert_eq!(fixture.pane.path.as_deref(), Some("docs/steps.md"));
    assert_eq!(fixture.pane.rendered(), "Three steps are under water.");
    fixture.click("Edit");
    assert_eq!(fixture.pane.mode, EditorMode::Edit);
    fixture.click("Preview");
    assert_eq!(fixture.pane.rendered(), "Three steps are under water.");
    // The shortcut does the same, and goes back to a split when that is
    // how the text was last edited.
    fixture.pane.toggle_preview();
    assert_eq!(fixture.pane.mode, EditorMode::Edit);
    fixture.click("Split");
    fixture.pane.toggle_preview();
    assert_eq!(fixture.pane.mode, EditorMode::Preview);
    fixture.pane.toggle_preview();
    assert_eq!(fixture.pane.mode, EditorMode::Split);
}

#[test]
fn the_quick_list_holds_web_pages_and_hands_them_to_the_window() {
    let mut fixture = project("quick");
    let _ = fixture.pane.open_switcher(PANE, Some(&fixture.index));
    let query = EditorMessage::SwitcherQuery("report".into());
    let _ = fixture.pane.update(PANE, query, Some(&fixture.index));
    let chosen = fixture.pane.chosen(&EditorMessage::SwitcherOpen(None));
    assert_eq!(chosen.as_deref(), Some("docs/report.html"));
    let open = EditorMessage::Open("PLAN.md".into());
    assert_eq!(fixture.pane.chosen(&open).as_deref(), Some("PLAN.md"));
    assert_eq!(fixture.pane.chosen(&EditorMessage::FindNext), None);
}

#[test]
fn code_is_never_drawn_as_a_note() {
    let mut fixture = project("code");
    let _ = fixture.pane.open("src/lamp.rs");
    assert_eq!(fixture.pane.shown(), EditorMode::Edit);
    assert!(!fixture.shows("Preview"));
    // The next note is read again, not edited.
    let _ = fixture.pane.open("PLAN.md");
    assert_eq!(fixture.pane.shown(), EditorMode::Preview);
}

#[test]
fn nothing_opens_from_outside_the_folder() {
    let mut fixture = project("outside");
    let outside = fixture.pane.root.with_extension("outside.md");
    std::fs::write(&outside, "elsewhere\n").unwrap();
    let name = outside.file_name().unwrap().to_string_lossy().into_owned();
    let _ = fixture.pane.open(&format!("../{name}"));
    assert_eq!(fixture.pane.path, None);
    assert!(fixture.shows(&format!("../{name} leads out of this folder")));
    let _ = std::fs::remove_file(outside);
}

#[test]
fn only_a_picture_inside_the_folder_is_drawn() {
    let mut fixture = project("pictures");
    let root = fixture.pane.root.clone();
    std::fs::write(root.join("docs/lamp.png"), "made up").unwrap();
    std::fs::write(root.with_extension("png"), "made up").unwrap();
    let outside = format!("../../{}.png", root.file_name().unwrap().display());
    let note = format!("![a](lamp.png) ![b]({outside}) ![c](https://example.org/c.png)\n");
    std::fs::write(root.join("docs/steps.md"), note).unwrap();
    let _ = fixture.pane.open("docs/steps.md");
    let drawn: Vec<(&str, &PathBuf)> = fixture
        .pane
        .images
        .iter()
        .map(|(link, path)| (link.as_str(), path))
        .collect();
    assert_eq!(drawn, [("lamp.png", &root.join("docs/lamp.png"))]);
    let _ = std::fs::remove_file(root.with_extension("png"));
}

#[test]
fn a_narrow_pane_shows_the_list_or_the_note_and_nothing_past_its_edge() {
    let mut fixture = project("narrow");
    let width = 320.0;
    let draw = |fixture: &Fixture, click: Option<&str>| -> (bool, bool, Vec<Message>) {
        let view = fixture
            .pane
            .view(PANE, Some(&fixture.index), Mode::Light, true);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (width, 400.0), view);
        let listed = ui.find("0001-relay").is_ok();
        let preview = ui.find("Preview").ok();
        if let Some(found) = &preview {
            let bounds = iced_test::selector::Bounded::bounds(found);
            assert!(bounds.x + bounds.width <= width, "{bounds:?}");
        }
        if let Some(words) = click {
            assert!(ui.click(words).is_ok(), "nothing reads {words:?}");
        }
        (listed, preview.is_some(), ui.into_messages().collect())
    };
    let steps = [
        ("steps", true, false),
        ("Files", false, true),
        ("Back", true, false),
    ];
    for (press, list, note) in steps {
        let (listed, shown, sent) = draw(&fixture, Some(press));
        assert_eq!((listed, shown), (list, note), "before {press}");
        for message in sent {
            if let Message::Editor(PANE, message) = message {
                let _ = fixture.pane.update(PANE, message, Some(&fixture.index));
            }
        }
    }
    let (listed, shown, _) = draw(&fixture, None);
    assert_eq!((listed, shown), (false, true));
}
