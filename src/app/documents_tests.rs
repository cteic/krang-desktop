//! The real window with a made-up project. Starting the app opens the `kd`
//! socket in the state folder, so this runs only when asked:
//!
//!   KRANG_STATE_DIR=$(mktemp -d) cargo test -- --ignored project_documents

use std::sync::{Arc, Mutex};

use super::*;
use crate::app::Options;
use crate::kd::protocol as kd;

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

/// An editor pane: its id, the open file and how it is shown.
type Editor = (u64, Option<String>, EditorMode);

/// The editor panes and web panes of the shown tab.
fn shown(app: &App) -> (Vec<Editor>, Vec<String>) {
    let (mut editors, mut pages) = (Vec::new(), Vec::new());
    for id in leaf_ids(&app.tab().grid, app.tab().grid.layout()) {
        match &app.panes[&id].body {
            Body::Editor(editor) => editors.push((id, editor.path.clone(), editor.mode)),
            Body::Web(web) => pages.push(web.address.clone()),
            _ => {}
        }
    }
    (editors, pages)
}

#[test]
#[ignore = "opens the kd socket: run it with KRANG_STATE_DIR set to a throwaway folder"]
fn project_documents_open_from_the_rail_and_links_stay_in_the_app() {
    let state = std::env::var_os("KRANG_STATE_DIR").expect("set KRANG_STATE_DIR");
    // A notice starts a timer, and a timer needs a runtime.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let root = Path::new(&state).join("pier-lights");
    write(&root, "PLAN.md", "See [why](docs/adr/0001.md).\n");
    write(&root, "docs/adr/0001.md", "Because.\n");
    write(&root, "docs/report.html", "<h1>Report</h1>\n");
    let root = std::fs::canonicalize(root).unwrap();
    let (mut app, _unrun) = App::boot(Options {
        layouts: Vec::new(),
        fresh: true,
        selftest: None,
    });
    app.persist = false;
    let _ = app.update(Message::Documents);
    assert!(app.notice.take().is_some(), "a tab with no project says so");

    let _ = app.open_project(&root.to_string_lossy());
    let mut ui = iced_test::simulator(app.view());
    assert!(ui.click("Documents").is_ok());
    for message in ui.into_messages().collect::<Vec<_>>() {
        let _ = app.update(message);
    }
    let index = Arc::new(Mutex::new(Some(Index::open_project(&root, ""))));
    let _ = app.update(Message::VaultOpened(root.clone(), index));
    let id = match shown(&app).0.as_slice() {
        [(id, None, EditorMode::Preview)] => *id,
        other => panic!("{other:?}"),
    };
    // A second press goes to the same pane.
    let _ = app.update(Message::Documents);
    assert_eq!(shown(&app).0.len(), 1);

    let send = |app: &mut App, message| app.update(Message::Editor(id, message));
    let _ = send(&mut app, EditorMessage::Open("PLAN.md".into()));
    let follow = |url: &str| EditorMessage::PreviewLink(url.to_string());
    let _ = send(&mut app, follow("docs/adr/0001.md"));
    let reading = Some(String::from("docs/adr/0001.md"));
    assert_eq!(shown(&app).0, [(id, reading.clone(), EditorMode::Preview)]);

    // A link that goes nowhere, or out of the project, changes nothing.
    for url in [
        "../../../other.md",
        "missing.md",
        "wiki:Missing",
        "demo:run",
    ] {
        let _ = send(&mut app, follow(url));
        assert!(app.notice.take().is_some(), "{url} says nothing");
        assert_eq!(shown(&app).0[0].1, reading);
    }
    assert!(!root.join("Missing.md").exists());

    // A page opens in a web pane, and a local app takes the same one.
    let _ = send(&mut app, EditorMessage::Open("docs/report.html".into()));
    let page = root.join("docs/report.html");
    assert_eq!(shown(&app).1, [page.to_string_lossy()]);
    let _ = send(&mut app, follow("http://localhost:3000/"));
    assert_eq!(shown(&app).1, ["http://localhost:3000/"]);

    // `kd view` shows a note as it reads, under its project.
    let path = root.join("PLAN.md").to_string_lossy().into_owned();
    let (_, _unrun) = app.run_tool(id, kd::Command::View { path, down: true });
    let (editors, _) = shown(&app);
    let plan = Some(String::from("PLAN.md"));
    let opened = |(_, path, mode): &Editor| *path == plan && *mode == EditorMode::Preview;
    assert!(editors.iter().any(opened), "{editors:?}");

    // Edits that a save refused outlive their pane.
    let typed = iced::widget::text_editor::Edit::Insert('x');
    let typed = iced::widget::text_editor::Action::Edit(typed);
    let _ = send(&mut app, EditorMessage::Action(typed));
    write(&root, "docs/adr/0001.md", "Changed.\n");
    let _ = app.update(Message::ClosePane(id));
    let copy = Path::new(&state).join("unsaved/0001-1.md");
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "xBecause.\n");
    let kept = std::fs::read_to_string(root.join("docs/adr/0001.md"));
    assert_eq!(kept.unwrap(), "Changed.\n");
    if let Some(tool) = &app.tool {
        tool.close();
    }
}
