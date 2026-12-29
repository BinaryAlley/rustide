//! Integration tests for Git's links to the Solution Explorer (specs/git/connections-to-other-features.md, GITLINK-001, GITLINK-002, GITLINK-020 to
//! GITLINK-026): the status glyphs in `solution-explorer.tree`, the pending changes filter and the Git submenu, with the Git service and the Solution
//! Explorer of the workbench.

use std::{error::Error, fs, path::PathBuf, sync::Arc};

use rustide_commands::{CommandId, CommandOutcome};
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, ConflictKind, GitServiceOptions, RepositoryPath, RepositoryReading,
    fixtures::{FakeOperationRunner, FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// The solution the tests open: a folder that holds files on disk at the solution's root.
const SOLUTION: &str = r#"<Solution><Folder Name="/src/"><File Path="src/Changed.cs" /><File Path="src/Staged.cs" /><File Path="src/New.cs" /><File Path="src/Clash.cs" /><File Path="src/Ignored.log" /><File Path="src/Clean.cs" /></Folder></Solution>"#;

/// The solution row of the tree, as state shows it.
const SOLUTION_ROW: &str = "Solution 'Sample' (0 of 0 projects)";

/// The command of the pending changes filter (SETOOL-011).
const PENDING_CHANGES_FILTER: &str = "solution-explorer.pending-changes-filter";

/// Returns a changed file at `path` in `section` with `kind`.
pub(crate) fn changed(path: &str, section: ChangeSection, kind: ChangeKind) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.as_bytes().to_vec()), old_path: None, section, kind }
}

/// Returns a repository path for the file or folder at `path`.
fn repository_path(path: &str) -> RepositoryPath {
    RepositoryPath::from_bytes(path.as_bytes().to_vec())
}

/// The repository of the tests: one changed file of each state a file can show as a glyph, and one ignored file.
fn repository() -> (Vec<ChangedFile>, Vec<RepositoryPath>) {
    (
        vec![
            changed("src/Changed.cs", ChangeSection::Changes, ChangeKind::Modified),
            changed("src/New.cs", ChangeSection::Changes, ChangeKind::Added),
            changed("src/Staged.cs", ChangeSection::Staged, ChangeKind::Modified),
            changed("src/Clash.cs", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified)),
        ],
        vec![repository_path("src/Ignored.log")],
    )
}

/// The workbench with a solution and a Git service whose reads the test answers, and whose operations the test watches.
pub(crate) struct GitLinkShell {
    /// The workbench and its window.
    pub(crate) shell: EditShell,
    /// The reads that Git started.
    pub(crate) reader: FakeRepositoryReader,
    /// The operations that Git started.
    operations: FakeOperationRunner,
}

impl GitLinkShell {
    /// Sets up the workbench with the solution open and one read of the repository answered with `files` and `ignored_files`.
    ///
    /// # Errors
    ///
    /// Returns why something could not be set up.
    pub(crate) fn with_repository(mut files: Vec<ChangedFile>, mut ignored_files: Vec<RepositoryPath>) -> Result<Self, Box<dyn Error>> {
        let reader = FakeRepositoryReader::default();
        let operations = FakeOperationRunner::default();
        let (watch, events, _) = FolderWatch::with_reporter();
        let options = GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events).with_operation_runner(Arc::new(operations.clone()));
        let shell = EditShell::with_solution(SOLUTION, options)?;
        files.sort_by(|one, other| one.path.cmp(&other.path).then(one.section.cmp(&other.section)));
        ignored_files.sort_unstable();
        let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(shell.folder().to_path_buf()),
            files: Override::Fixed(files),
            ignored_files: Override::Fixed(ignored_files),
            ..RepositorySnapshotOverrides::default()
        });
        let read = reader.next_read().ok_or("the repository is not read")?;
        if !read.answer(RepositoryReading::Ready(Box::new(snapshot))) {
            return Err("nobody wants to know about the repository".into());
        }
        let shell = Self { shell, reader, operations };
        shell.settle();
        Ok(shell)
    }

    /// Lets everything that waits happen.
    pub(crate) fn settle(&self) {
        self.shell.settle();
        self.shell.context.run_until_parked();
    }

    /// Returns the rows that `solution-explorer.tree` lists.
    fn rows(&self) -> Vec<Value> {
        self.shell.state("solution-explorer.tree").get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the row whose text is `text`, or an empty value when there is none.
    fn row(&self, text: &str) -> Value {
        self.rows().into_iter().find(|row| row.get("text") == Some(&json!(text))).unwrap_or(Value::Null)
    }

    /// Returns the key of the row whose text is `text`.
    fn key(&self, text: &str) -> String {
        self.row(text).get("key").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns the status of the row whose text is `text`.
    fn status_of(&self, text: &str) -> Value {
        self.row(text).get("status").cloned().unwrap_or(Value::Null)
    }

    /// Returns the visible rows as their depths and texts show them.
    fn outline(&self) -> Vec<String> {
        self.rows()
            .iter()
            .map(|row| {
                let depth = usize::try_from(row.get("depth").and_then(Value::as_u64).unwrap_or_default()).unwrap_or_default();
                let text = row.get("text").and_then(Value::as_str).unwrap_or_default();
                format!("{}{text}", "  ".repeat(depth))
            })
            .collect()
    }

    /// Runs the command `id` on the node whose text is `text`, and lets everything that follows happen.
    fn run_on(&self, id: &'static str, text: &str) -> CommandOutcome {
        let key = self.key(text);
        let outcome = self.shell.run(id, &[("node", &key)]);
        self.settle();
        outcome
    }

    /// Expands the node whose text is `text`.
    fn expand(&self, text: &str) {
        let outcome = self.run_on("solution-explorer.expand-node", text);
        assert_eq!(outcome, CommandOutcome::Completed, "expands {text}");
    }

    /// Selects the node whose text is `text`.
    fn select(&self, text: &str) {
        let outcome = self.run_on("solution-explorer.select-node", text);
        assert_eq!(outcome, CommandOutcome::Completed, "selects {text}");
    }

    /// Returns the toolbar button of `command`, as state lists it.
    fn toolbar_button(&self, command: &str) -> Value {
        self.shell
            .state("solution-explorer.tree")
            .get("toolbar")
            .and_then(Value::as_array)
            .and_then(|buttons| buttons.iter().find(|button| button.get("command") == Some(&json!(command))))
            .cloned()
            .unwrap_or_default()
    }

    /// Returns the "Git" submenu in the selected node's context menu, as state lists it.
    fn git_submenu(&self) -> Value {
        self.shell
            .state("solution-explorer.tree")
            .get("contextMenu")
            .and_then(Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row.get("kind") == Some(&json!("submenu")) && row.get("label") == Some(&json!("Git"))))
            .cloned()
            .unwrap_or_default()
    }
}

/// Returns the rows of a submenu as the tests compare them: `command | label | whether it is implemented`, and `---` for a line.
fn menu_lines(submenu: &Value) -> Vec<String> {
    submenu
        .get("rows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|row| {
            if row.get("kind") == Some(&json!("separator")) {
                return "---".to_owned();
            }
            format!(
                "{} | {} | {}",
                row.get("command").and_then(Value::as_str).unwrap_or_default(),
                row.get("label").and_then(Value::as_str).unwrap_or_default(),
                row.get("isImplemented").and_then(Value::as_bool).unwrap_or_default(),
            )
        })
        .collect()
}

/// Covers GITLINK-001, GITLINK-020, GITLINK-021 and GITLINK-023: the Solution Explorer shows the state of each file as its glyph's status, the solution
/// folder has no glyph, and the solution shows the state of its own file only while other files keep the padlock.
#[test]
fn state_when_git_has_changes_should_show_the_status_of_each_file_and_the_nodes_above_them() {
    // Arrange
    let (files, ignored) = repository();
    let shell = GitLinkShell::with_repository(files, ignored).expect("the shell is set up");
    shell.expand("src");

    // Act
    let cases = [
        ("Changed.cs", json!("modified")),
        ("Staged.cs", json!("modified")),
        ("New.cs", json!("new")),
        ("Clash.cs", json!("conflict")),
        ("Ignored.log", json!("ignored")),
        ("Clean.cs", json!("unchanged")),
        ("src", Value::Null),
        (SOLUTION_ROW, json!("unchanged")),
    ];

    // Assert
    for (text, expected) in cases {
        assert_eq!(shell.status_of(text), expected, "{text}");
    }
}

/// Covers GITLINK-021: a file with changes on disk that the solution does not show leaves the solution folder without a glyph and the solution with the
/// padlock.
#[test]
fn state_when_only_a_file_outside_the_tree_changed_should_keep_the_padlock() {
    // Arrange
    let shell =
        GitLinkShell::with_repository(vec![changed("outside.txt", ChangeSection::Changes, ChangeKind::Modified)], Vec::new()).expect("the shell is set up");
    shell.expand("src");

    // Act
    let statuses = ["Clean.cs", "src", SOLUTION_ROW].map(|text| shell.status_of(text));

    // Assert
    assert_eq!(statuses, [json!("unchanged"), Value::Null, json!("unchanged")]);
}

/// Covers GITLINK-002, GITLINK-024 and SETOOL-011: the pending changes filter shows only the files with changes and the nodes above them, the search works
/// inside it, and both follow the one Git state when Git is read again.
#[test]
fn run_when_the_pending_changes_filter_turns_on_should_show_only_changed_files_and_follow_the_git_state() {
    // Arrange
    let (files, ignored) = repository();
    let shell = GitLinkShell::with_repository(files, ignored).expect("the shell is set up");
    shell.expand("src");
    let full = shell.outline();
    let off_button = shell.toolbar_button(PENDING_CHANGES_FILTER);

    // Act
    let turned_on = shell.shell.run(PENDING_CHANGES_FILTER, &[]);
    shell.settle();
    let filtered = shell.outline();
    let on_button = shell.toolbar_button(PENDING_CHANGES_FILTER);
    let searched = shell.shell.run("solution-explorer.search-for", &[("text", "Changed")]);
    shell.settle();
    let found = shell.outline();
    let is_match = shell.row("Changed.cs").get("isMatch").cloned().unwrap_or_default();
    let cleared = shell.shell.run("solution-explorer.clear-search", &[]);
    shell.settle();
    let after_clear = shell.outline();
    let refreshed = shell.shell.run("git.refresh", &[]);
    shell.settle();
    let read = shell.reader.next_read().expect("the refresh reads the repository");
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(shell.shell.folder().to_path_buf()),
        files: Override::Fixed(vec![changed("src/Clean.cs", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });
    assert!(read.answer(RepositoryReading::Ready(Box::new(snapshot))), "the read is wanted");
    shell.settle();
    let after_refresh = shell.outline();
    let turned_off = shell.shell.run(PENDING_CHANGES_FILTER, &[]);
    shell.settle();
    let off_again = shell.toolbar_button(PENDING_CHANGES_FILTER);
    let restored = shell.outline();
    let statuses = ["Changed.cs", "Clean.cs", SOLUTION_ROW].map(|text| shell.status_of(text));

    // Assert
    assert_eq!(off_button.get("isImplemented"), Some(&json!(true)), "the filter works: {off_button}");
    assert_eq!(off_button.get("isChecked"), Some(&json!(false)), "{off_button}");
    assert_eq!(turned_on, CommandOutcome::Completed);
    assert_eq!(
        filtered,
        [SOLUTION_ROW, "  src", "    Changed.cs", "    Clash.cs", "    New.cs", "    Staged.cs"],
        "the changed files with the nodes above them"
    );
    assert_eq!(on_button.get("isChecked"), Some(&json!(true)), "{on_button}");
    assert_eq!(searched, CommandOutcome::Completed);
    assert_eq!(found, [SOLUTION_ROW, "  src", "    Changed.cs"], "the search works inside the filter");
    assert_eq!(is_match, json!(true));
    assert_eq!(cleared, CommandOutcome::Completed);
    assert_eq!(after_clear, filtered, "clearing the search shows the filtered tree again");
    assert_eq!(refreshed, CommandOutcome::Completed);
    assert_eq!(after_refresh, [SOLUTION_ROW, "  src", "    Clean.cs"], "the filter follows the new state");
    assert_eq!(turned_off, CommandOutcome::Completed);
    assert_eq!(off_again.get("isChecked"), Some(&json!(false)), "{off_again}");
    assert_eq!(restored, full, "turning the filter off shows the whole tree again");
    assert_eq!(
        statuses,
        [json!("unchanged"), json!("modified"), json!("unchanged")],
        "the glyphs follow the new state, and the solution keeps the state of its own file"
    );
}

/// Covers GITLINK-025: the selected node's context menu has a "Git" submenu whose rows are Git's commands with the file's state choosing Stage or Unstage,
/// and follows the commands' implementation.
#[test]
fn state_when_a_node_is_selected_should_show_the_git_submenu_of_its_context_menu() {
    // Arrange
    let (files, ignored) = repository();
    let shell = GitLinkShell::with_repository(files, ignored).expect("the shell is set up");
    shell.expand("src");

    // Act
    shell.select("Changed.cs");
    let changed = shell.git_submenu();
    shell.select("Staged.cs");
    let staged = shell.git_submenu();
    shell.select("Clean.cs");
    let clean = shell.git_submenu();
    shell.select(SOLUTION_ROW);
    let solution = shell.git_submenu();

    // Assert
    assert_eq!(changed.get("isImplemented"), Some(&json!(true)), "the submenu holds commands that work: {changed}");
    assert_eq!(
        menu_lines(&changed),
        [
            "git.commit-or-stash | Commit or Stash... | true",
            "git.stage | Stage | true",
            "git.undo-changes | Undo Changes | true",
            "---",
            "git.view-file-history | View History | true",
            "git.compare-with-unmodified | Compare with Unmodified... | true",
            "git.toggle-annotate | Blame (Annotate) | true",
            "---",
            "git.ignore-and-untrack | Ignore and Untrack item | true",
        ]
    );
    assert_eq!(menu_lines(&staged).get(1).map(String::as_str), Some("git.unstage | Unstage | true"), "a file with only staged changes offers Unstage");
    assert_eq!(menu_lines(&clean).get(1).map(String::as_str), Some("git.stage | Stage | true"), "a clean file offers Stage");
    assert_eq!(
        menu_lines(&solution),
        [
            "git.commit-or-stash | Commit or Stash... | true",
            "git.stage | Stage | true",
            "git.undo-changes | Undo Changes | true",
            "---",
            "git.view-file-history | View History | true",
        ],
        "the solution's Git rows act on everything under it"
    );
}

/// Covers GITLINK-026: the file operations of the Solution Explorer do not stage the file by themselves and do not start a Git operation.
#[test]
fn run_when_a_file_operation_is_tried_should_not_stage_or_start_a_git_operation() {
    // Arrange
    let (files, ignored) = repository();
    let shell = GitLinkShell::with_repository(files, ignored).expect("the shell is set up");
    shell.expand("src");
    let file: PathBuf = shell.shell.folder().join("src").join("Changed.cs");
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).expect("the folder can be made");
    }
    fs::write(&file, "class Changed {}\n").expect("the file can be written");
    shell.select("Changed.cs");
    let key = shell.key("Changed.cs");

    // Act
    let commands = ["solution-explorer.rename", "solution-explorer.delete"];
    let outcomes = commands.map(|command| shell.shell.run(command, &[("node", &key)]));
    let removed = shell.shell.run("solution-explorer.remove", &[("node", &key)]);
    shell.settle();
    let is_implemented = commands.map(|command| shell.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(command))));

    // Assert
    assert_eq!(
        outcomes.each_ref().map(|outcome| matches!(outcome, CommandOutcome::NotImplemented { .. })),
        [false, true],
        "deleting does nothing yet, and renaming begins with the name: {outcomes:?}"
    );
    assert_eq!(is_implemented, [true, false], "and only deleting is shown as not implemented");
    assert!(matches!(removed, CommandOutcome::Failed { .. }), "only references to projects can be removed: {removed:?}");
    assert!(shell.operations.next_operation().is_none(), "no Git operation, such as staging, is started");
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("class Changed {}\n"), "the file stays where it was");
    assert_eq!(shell.status_of("Changed.cs"), json!("modified"), "and Git still shows its change");
}
