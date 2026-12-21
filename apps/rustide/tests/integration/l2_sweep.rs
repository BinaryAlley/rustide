//! Integration tests for the Git links of the Solution Explorer through automation and the workbench, added in the sweep of stage L2
//! (specs/git/connections-to-other-features.md, GITBASE-004 and GITLINK-020 to GITLINK-024; AGENTS.md rules 61 and 62).

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::CommandOutcome;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, GitServiceOptions, RepositoryPath, RepositoryReading,
    fixtures::{FakeOperationRunner, FakeRepositoryReader, RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_platform::FolderWatch;
use rustide_testkit::Override;
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::workbench::{open_solution_as_a_person, read_state, run_command, tree_row_key, wait_until_loaded};

/// The solution the tests open: a solution folder holding two files at the solution's root.
const SOLUTION: &str = r#"<Solution><Folder Name="/src/"><File Path="src/Changed.cs" /><File Path="src/Clean.cs" /></Folder></Solution>"#;

/// The solution row of the tree, as state shows it.
const SOLUTION_ROW: &str = "Solution 'Sample' (0 of 0 projects)";

/// The command of the pending changes filter (SETOOL-011).
const PENDING_CHANGES_FILTER: &str = "solution-explorer.pending-changes-filter";

/// The workbench with the solution open and a Git service whose reads the test answers.
struct GitLinksShell {
    /// The application.
    context: TestAppContext,
    /// The reads that Git started.
    reader: FakeRepositoryReader,
    /// The folder the solution and its files are in.
    folder: tempfile::TempDir,
}

impl GitLinksShell {
    /// Sets up the workbench with the solution open and no read answered yet.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the folder or the solution could not be set up.
    fn with_solution() -> Result<Self, Box<dyn Error>> {
        let context = TestAppContext::single();
        let reader = FakeRepositoryReader::default();
        let operations = FakeOperationRunner::default();
        let (watch, events, _) = FolderWatch::with_reporter();
        let options = GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events).with_operation_runner(Arc::new(operations));
        let host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| Workbench::create_with_git(app, host, options))?;
        let folder = tempfile::tempdir()?;
        let solution = folder.path().join("Sample.slnx");
        fs::write(&solution, SOLUTION)?;
        if open_solution_as_a_person(&context, &solution) != CommandOutcome::Completed {
            return Err("the solution did not open".into());
        }
        wait_until_loaded(&context, &workbench);
        Ok(Self { context, reader, folder })
    }

    /// Answers the next read that Git started with `reading`, and lets everything that follows happen.
    ///
    /// # Errors
    ///
    /// Returns why no read was waiting, or nobody wanted its result.
    fn answer(&self, reading: RepositoryReading) -> Result<(), String> {
        self.context.run_until_parked();
        let read = self.reader.next_read().ok_or("no read was started")?;
        if !read.answer(reading) {
            return Err("nobody wanted the read".to_owned());
        }
        self.settle();
        Ok(())
    }

    /// Lets everything that waits happen.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.run_until_parked();
    }

    /// Returns the folder the solution and its files are in.
    fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// Returns the rows of `state`, as the state lists them.
    fn rows(state: &Value) -> Vec<Value> {
        state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the row whose text is `text` in `rows`, or an empty value when there is none.
    fn row(rows: &[Value], text: &str) -> Value {
        rows.iter().find(|row| row.get("text") == Some(&json!(text))).cloned().unwrap_or(Value::Null)
    }

    /// Returns the status of `row`'s row in `rows`, or `null` when it has none.
    fn status(rows: &[Value], text: &str) -> Value {
        Self::row(rows, text).get("status").cloned().unwrap_or(Value::Null)
    }

    /// Returns the visible rows as their depths and texts show them.
    fn outline(rows: &[Value]) -> Vec<String> {
        rows.iter()
            .map(|row| {
                let depth = usize::try_from(row.get("depth").and_then(Value::as_u64).unwrap_or_default()).unwrap_or_default();
                let text = row.get("text").and_then(Value::as_str).unwrap_or_default();
                format!("{}{text}", "  ".repeat(depth))
            })
            .collect()
    }
}

/// Returns the pending changes filter button as `state` lists it.
fn filter_button(state: &Value) -> Value {
    state
        .get("toolbar")
        .and_then(Value::as_array)
        .and_then(|buttons| buttons.iter().find(|button| button.get("command") == Some(&json!(PENDING_CHANGES_FILTER))))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Returns a changed file at `path` in `section` with `kind`.
fn changed_file(path: &str, section: ChangeSection, kind: ChangeKind) -> ChangedFile {
    ChangedFile { path: RepositoryPath::from_bytes(path.as_bytes().to_vec()), old_path: None, section, kind }
}

/// Covers GITLINK-020, GITLINK-023, GITLINK-024 and AGENTS.md rules 61 and 62: an agent reads each row's status and runs the pending changes filter through
/// automation, and the filtered rows carry their status.
#[test]
fn answer_request_when_the_pending_changes_filter_is_used_should_read_the_statuses_of_the_shown_rows() {
    // Arrange
    let shell = GitLinksShell::with_solution().expect("the shell is set up");
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(shell.folder().to_path_buf()),
        files: Override::Fixed(vec![changed_file("src/Changed.cs", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });
    shell.answer(RepositoryReading::Ready(Box::new(snapshot))).expect("the read is answered");
    let tree = read_state(&shell.context, "solution-explorer.tree");
    let src = tree_row_key(&tree, "src");
    let expanded = run_command(&shell.context, "solution-explorer.expand-node", &[("node", &src)]);
    assert!(matches!(expanded, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "expand: {expanded:?}");

    // Act
    let before = GitLinksShell::rows(&read_state(&shell.context, "solution-explorer.tree"));
    let filtered = run_command(&shell.context, PENDING_CHANGES_FILTER, &[]);
    shell.settle();
    let filtered_state = read_state(&shell.context, "solution-explorer.tree");
    let filtered_rows = GitLinksShell::rows(&filtered_state);

    // Assert
    assert_eq!(
        [
            GitLinksShell::status(&before, "Changed.cs"),
            GitLinksShell::status(&before, "Clean.cs"),
            GitLinksShell::status(&before, "src"),
            GitLinksShell::status(&before, SOLUTION_ROW)
        ],
        [json!("modified"), json!("unchanged"), Value::Null, json!("unchanged")],
        "every row of the full tree carries its status, the solution folder none and the solution its own file's"
    );
    assert!(matches!(filtered, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "filter outcome: {filtered:?}");
    assert_eq!(GitLinksShell::outline(&filtered_rows), [SOLUTION_ROW, "  src", "    Changed.cs"], "the filter shows the changed file and its nodes");
    assert_eq!(
        [
            GitLinksShell::status(&filtered_rows, "Changed.cs"),
            GitLinksShell::status(&filtered_rows, "src"),
            GitLinksShell::status(&filtered_rows, SOLUTION_ROW)
        ],
        [json!("modified"), Value::Null, json!("unchanged")],
        "the filtered rows carry their status"
    );
    let button = filter_button(&filtered_state);
    assert_eq!(button.get("isChecked"), Some(&json!(true)), "the toolbar says the filter is on: {button}");
    assert_eq!(button.get("isImplemented"), Some(&json!(true)), "{button}");
    assert_eq!(button.get("isEnabled"), Some(&json!(true)), "{button}");
}

/// Covers GITLINK-023 and GITLINK-024 and AGENTS.md rules 61 and 62: rows read in a part and rows of a search inside the pending changes filter carry their
/// status.
#[test]
fn answer_request_when_rows_are_read_in_a_part_or_searched_inside_the_filter_should_carry_their_status() {
    // Arrange
    let shell = GitLinksShell::with_solution().expect("the shell is set up");
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(shell.folder().to_path_buf()),
        files: Override::Fixed(vec![changed_file("src/Changed.cs", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });
    shell.answer(RepositoryReading::Ready(Box::new(snapshot))).expect("the read is answered");
    let filtered = run_command(&shell.context, PENDING_CHANGES_FILTER, &[]);
    assert!(matches!(filtered, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "filter outcome: {filtered:?}");
    shell.settle();

    // Act
    let part = shell
        .context
        .update(|app| answer_request(AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start: Some(0), count: Some(2) }, app));
    let searched = run_command(&shell.context, "solution-explorer.search-for", &[("text", "Changed")]);
    shell.settle();
    let search_rows = GitLinksShell::rows(&read_state(&shell.context, "solution-explorer.tree"));

    // Assert
    let AutomationResponse::State { value: part, .. } = part else { panic!("the part read is not a state: {part:?}") };
    let part_rows = GitLinksShell::rows(&part);
    assert_eq!(part_rows.len(), 2, "the part holds two rows");
    assert_eq!(part.get("firstRow"), Some(&json!(0)));
    assert_eq!(part.get("rowCount"), Some(&json!(3)));
    assert_eq!(
        [GitLinksShell::status(&part_rows, SOLUTION_ROW), GitLinksShell::status(&part_rows, "src")],
        [json!("unchanged"), Value::Null],
        "rows read in a part carry their status"
    );
    assert!(matches!(searched, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "search outcome: {searched:?}");
    assert_eq!(GitLinksShell::outline(&search_rows), [SOLUTION_ROW, "  src", "    Changed.cs"], "the search inside the filter");
    assert_eq!(GitLinksShell::status(&search_rows, "Changed.cs"), json!("modified"), "a searched row carries its status");
    assert_eq!(GitLinksShell::row(&search_rows, "Changed.cs").get("isMatch"), Some(&json!(true)), "the row is the match");
}

/// Covers GITBASE-004, GITLINK-022 and GITLINK-024: with no repository nothing shows a status, the filter shows no files, and turning it off restores the tree.
#[test]
fn answer_request_when_the_solution_is_in_no_repository_should_show_no_statuses_and_no_filtered_files() {
    // Arrange
    let shell = GitLinksShell::with_solution().expect("the shell is set up");
    shell.answer(RepositoryReading::NoRepository).expect("the read is answered");
    let tree = read_state(&shell.context, "solution-explorer.tree");
    let src = tree_row_key(&tree, "src");
    let expanded = run_command(&shell.context, "solution-explorer.expand-node", &[("node", &src)]);
    assert!(matches!(expanded, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "expand: {expanded:?}");
    let before = GitLinksShell::rows(&read_state(&shell.context, "solution-explorer.tree"));

    // Act
    let filtered = run_command(&shell.context, PENDING_CHANGES_FILTER, &[]);
    shell.settle();
    let filtered_state = read_state(&shell.context, "solution-explorer.tree");
    let filtered_rows = GitLinksShell::rows(&filtered_state);
    let restored = run_command(&shell.context, PENDING_CHANGES_FILTER, &[]);
    shell.settle();
    let after = GitLinksShell::rows(&read_state(&shell.context, "solution-explorer.tree"));

    // Assert
    assert_eq!(
        [GitLinksShell::status(&before, "Changed.cs"), GitLinksShell::status(&before, "src"), GitLinksShell::status(&before, SOLUTION_ROW)],
        [Value::Null, Value::Null, Value::Null],
        "no row shows a status without a repository"
    );
    assert!(matches!(filtered, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "filter outcome: {filtered:?}");
    assert_eq!(filtered_rows, Vec::<Value>::new(), "the filter shows no files without a repository");
    assert_eq!(filter_button(&filtered_state).get("isChecked"), Some(&json!(true)), "the filter is on");
    assert!(matches!(restored, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "restore outcome: {restored:?}");
    assert_eq!(GitLinksShell::outline(&after), GitLinksShell::outline(&before), "turning the filter off restores the tree");
}
