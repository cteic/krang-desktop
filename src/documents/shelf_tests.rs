use super::*;

/// A throwaway project folder, removed when the test ends.
struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Project {
    fn new(name: &str, files: &[&str]) -> Self {
        let root =
            std::env::temp_dir().join(format!("krang-documents-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let project = Self(std::fs::canonicalize(root).unwrap());
        for file in files {
            project.write(file, "# Made up\n");
        }
        project
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let git = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(args)
            .output();
        assert!(git.unwrap().status.success(), "git {args:?}");
    }

    fn link(&self, target: &Path, name: &str) {
        std::os::unix::fs::symlink(target, self.0.join(name)).unwrap();
    }

    fn paths(&self, limits: Limits) -> (Vec<String>, Shelf) {
        let shelf = Shelf::read(&self.0, &Rules::default(), limits);
        let paths = shelf.documents.iter().map(|document| document.path.clone());
        (paths.collect(), shelf)
    }
}

const FILES: [&str; 11] = [
    "src/main.rs",
    "docs/notes.md",
    "README.md",
    "docs/adr/0001-tides.md",
    "PLAN.md",
    "HANDOFF.md",
    "docs/evidence/report.html",
    "docs/secrets.md",
    ".env",
    "node_modules/pkg/README.md",
    "worktrees/fix/README.md",
];

const LISTED: [&str; 6] = [
    "PLAN.md",
    "docs/adr/0001-tides.md",
    "HANDOFF.md",
    "docs/evidence/report.html",
    "README.md",
    "docs/notes.md",
];

#[test]
fn a_plain_folder_is_walked_and_listed_by_group() {
    let project = Project::new("walk", &FILES);
    let (paths, shelf) = project.paths(LIMITS);
    assert_eq!(paths, LISTED);
    assert!(!shelf.cut);
    assert_eq!(shelf.summary(), "6 documents, 1 private hidden");
}

#[test]
fn a_repository_lists_new_files_and_leaves_ignored_and_deleted_ones_out() {
    let project = Project::new("git", &FILES);
    project.write(".gitignore", "drafts/\n*.tmp.md\n");
    project.write("drafts/idea.md", "ignored");
    project.write("docs/a.tmp.md", "ignored");
    project.write("gone.md", "deleted below");
    project.git(&["init", "-q"]);
    project.git(&["add", "README.md", "PLAN.md", "gone.md"]);
    std::fs::remove_file(project.0.join("gone.md")).unwrap();
    assert_eq!(project.paths(LIMITS).0, LISTED);
}

#[test]
fn a_list_cut_short_says_so_and_keeps_the_plans() {
    let project = Project::new("cut", &["a.md", "b.md", "docs/deep/PLAN.md"]);
    let (paths, shelf) = project.paths(Limits {
        documents: 2,
        ..LIMITS
    });
    assert_eq!(paths, ["docs/deep/PLAN.md", "a.md"]);
    assert_eq!(shelf.summary(), "First 2 documents. There may be more.");

    for limits in [
        Limits { depth: 1, ..LIMITS },
        Limits {
            folders: 1,
            ..LIMITS
        },
    ] {
        let (paths, shelf) = project.paths(limits);
        assert_eq!(paths, ["a.md", "b.md"]);
        assert!(shelf.cut);
    }
    project.git(&["init", "-q"]);
    let (paths, shelf) = project.paths(Limits { depth: 1, ..LIMITS });
    assert_eq!((paths.len(), shelf.cut), (2, true));
}

#[test]
fn a_link_that_leaves_the_project_is_refused() {
    let outside = Project::new("outside", &["elsewhere.md", "deep/page.md"]);
    let project = Project::new("links", &["docs/real.md", "docs/secrets.md"]);
    project.link(&outside.0.join("elsewhere.md"), "out.md");
    project.link(&outside.0.join("deep"), "folder");
    project.link(&project.0.join("docs/real.md"), "again.md");
    project.link(&project.0.join("docs/secrets.md"), "open.md");
    let (paths, shelf) = project.paths(LIMITS);
    assert_eq!(paths, ["docs/real.md"]);
    assert_eq!(shelf.private, 2);

    let refused = |path: &str| resolve(&project.0, path).unwrap_err();
    assert_eq!(refused("out.md"), Refusal::Outside);
    assert_eq!(refused("folder/page.md"), Refusal::Outside);
    assert_eq!(refused("open.md"), Refusal::Private);
    assert_eq!(refused("missing.md"), Refusal::Missing);
    let above = format!(
        "../{}/elsewhere.md",
        outside.0.file_name().unwrap().display()
    );
    assert_eq!(refused(&above), Refusal::Outside);
    assert!(leaves(&project.0, "out.md") && leaves(&project.0, &above));
    assert!(!leaves(&project.0, "again.md") && !leaves(&project.0, "missing.md"));
    let real = project.0.join("docs/real.md");
    assert_eq!(resolve(&project.0, "again.md"), Ok(real));
}
