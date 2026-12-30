//! Integration tests for the Git provider of the Solution Explorer (specs/git/connections-to-other-features.md, GITLINK-002, GITLINK-020, GITLINK-021,
//! GITLINK-023 to GITLINK-025): the status it gives a file, the files it names as changed and the rows of the Git submenu, all from the one Git state.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use rustide_commands::MenuItem;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, ConflictKind, RepositoryPath, RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_user_interface::{SolutionExplorerProvider, SolutionExplorerProviders, TreeMenuNode, TreeStatus};
use rustide_workspace::{FileKind, NodeKind};

use crate::git_shell::{GitShell, changed, work_folder, work_path};

/// The identifier of the command that stages a file (GITCHANGES-060).
const STAGE: &str = "git.stage";

/// The identifier of the command that unstages a file (GITCHANGES-061).
const UNSTAGE: &str = "git.unstage";

/// The identifier of the command that shows the Git Changes window (GITMENU-001).
const COMMIT_OR_STASH: &str = "git.commit-or-stash";

/// The identifier of the command that undoes a file's changes (GITCHANGES-062).
const UNDO_CHANGES: &str = "git.undo-changes";

/// The identifier of the command that shows a file's history (GITCHANGES-083).
const VIEW_FILE_HISTORY: &str = "git.view-file-history";

/// The identifier of the command that compares a file with its unmodified version (GITLINK-010).
const COMPARE_WITH_UNMODIFIED: &str = "git.compare-with-unmodified";

/// The identifier of the command that annotates a file (GITLINK-040).
const TOGGLE_ANNOTATE: &str = "git.toggle-annotate";

/// The identifier of the command that ignores a file and stops tracking it (GITCHANGES-065).
const IGNORE_AND_UNTRACK: &str = "git.ignore-and-untrack";

/// Returns the absolute path text that commands take for `relative`, below the repository's top folder.
fn command_path(relative: &str) -> String {
    if relative.is_empty() {
        return work_folder().to_string_lossy().into_owned();
    }
    format!("{}/{}", work_folder().to_string_lossy(), relative)
}

/// Returns the provider that Git registered in `shell`.
#[expect(clippy::expect_used, reason = "Git must register its Solution Explorer provider, or the test that asks for it fails")]
fn registered_provider(shell: &GitShell) -> SolutionExplorerProvider {
    let service = shell.context.update(SolutionExplorerProviders::global);
    shell.context.read(|app| service.read(app).all().first().cloned()).expect("Git registers a Solution Explorer provider")
}

/// Returns the status the provider gives the file at `path`.
fn status_of(shell: &GitShell, provider: &SolutionExplorerProvider, path: &Path) -> Option<TreeStatus> {
    shell.context.read(|app| (provider.file_status)(path, app))
}

/// Returns the menu rows that the provider gives `node`.
fn menu_of(shell: &GitShell, provider: &SolutionExplorerProvider, kind: NodeKind, path: Option<&Path>) -> Vec<MenuItem> {
    shell.context.read(|app| (provider.context_menu_rows)(TreeMenuNode { kind, path }, app))
}

/// One row of the Git submenu as the tests compare it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// A row that runs a command without arguments.
    Command(&'static str),
    /// A row that runs a command with the path argument.
    WithPath(&'static str, String),
    /// A separator.
    Line,
}

/// Returns `items` as [`Step`]s.
fn steps(items: &[MenuItem]) -> Vec<Step> {
    items
        .iter()
        .map(|item| match item {
            MenuItem::Command(id) => Step::Command(id.as_str()),
            MenuItem::DisabledCommand(id) => Step::WithPath(id.as_str(), "<disabled>".to_owned()),
            MenuItem::CommandRow(row) => Step::WithPath(row.command.as_str(), row.arguments.get("path").unwrap_or("<none>").to_owned()),
            MenuItem::Submenu { label, .. } | MenuItem::EmptySubmenu { label } => Step::Command(label),
            MenuItem::Separator => Step::Line,
        })
        .collect()
}

/// Returns a changed file that was renamed from `old`.
fn renamed(path: &str, old: &str) -> ChangedFile {
    ChangedFile {
        path: RepositoryPath::from_bytes(path.as_bytes().to_vec()),
        old_path: Some(RepositoryPath::from_bytes(old.as_bytes().to_vec())),
        section: ChangeSection::Staged,
        kind: ChangeKind::Renamed,
    }
}

/// Returns the repository of the tests with one changed file of each kind, an ignored file and an ignored folder.
fn repository() -> rustide_git::RepositorySnapshot {
    let mut files = vec![
        changed("src/Modified.cs", ChangeSection::Changes, ChangeKind::Modified),
        changed("src/Staged.cs", ChangeSection::Staged, ChangeKind::Modified),
        changed("src/NewStaged.cs", ChangeSection::Staged, ChangeKind::Added),
        changed("src/NewUntracked.cs", ChangeSection::Changes, ChangeKind::Added),
        changed("src/Copied.cs", ChangeSection::Staged, ChangeKind::Copied),
        renamed("src/Renamed.cs", "src/Old.cs"),
        changed("src/Gone.cs", ChangeSection::Changes, ChangeKind::Deleted),
        changed("src/Clash.cs", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified)),
    ];
    files.sort_by(|one, other| one.path.cmp(&other.path).then(one.section.cmp(&other.section)));
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(files),
        ignored_folders: Override::Fixed(vec![RepositoryPath::from_bytes(b"bin".to_vec())]),
        ignored_files: Override::Fixed(vec![RepositoryPath::from_bytes(b"src/Ignored.log".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Covers GITLINK-020 and GITLINK-023: a file's glyph stands for its state; a staged file looks like any other changed one, and a file outside the repository
/// has none.
#[test]
fn file_status_when_called_should_give_each_file_the_state_of_the_repository() {
    // Arrange
    let shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);

    // Act
    let cases = [
        ("modified", work_path("src/Modified.cs"), Some(TreeStatus::Modified)),
        ("staged modified", work_path("src/Staged.cs"), Some(TreeStatus::Modified)),
        ("staged new", work_path("src/NewStaged.cs"), Some(TreeStatus::New)),
        ("untracked", work_path("src/NewUntracked.cs"), Some(TreeStatus::New)),
        ("copied", work_path("src/Copied.cs"), Some(TreeStatus::New)),
        ("renamed", work_path("src/Renamed.cs"), Some(TreeStatus::Modified)),
        ("deleted", work_path("src/Gone.cs"), Some(TreeStatus::Modified)),
        ("in conflict", work_path("src/Clash.cs"), Some(TreeStatus::InConflict)),
        ("ignored file", work_path("src/Ignored.log"), Some(TreeStatus::Ignored)),
        ("in an ignored folder", work_path("bin/output.dll"), Some(TreeStatus::Ignored)),
        ("in an ignored folder, not changed", work_path("bin/other.dll"), Some(TreeStatus::Ignored)),
        ("known and unchanged", work_path("src/Clean.cs"), Some(TreeStatus::Unchanged)),
        ("outside the repository", work_path("../Elsewhere/File.cs"), None),
    ];

    // Assert
    for (case, path, expected) in cases {
        assert_eq!(status_of(&shell, &provider, &path), expected, "case: {case}");
    }
}

/// Covers GITLINK-020: a file in the repository that Git does not know yet is new, not unchanged.
#[test]
fn file_status_when_a_file_is_untracked_should_give_new() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![changed("Notes.txt", ChangeSection::Changes, ChangeKind::Added)]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let provider = registered_provider(&shell);

    // Act
    let status = status_of(&shell, &provider, &work_path("Notes.txt"));

    // Assert
    assert_eq!(status, Some(TreeStatus::New));
}

/// Covers GITLINK-022 and GITBASE-004: while the repository is read or cannot be used, the provider has no status and no changed files.
#[test]
fn file_status_when_there_is_no_ready_repository_should_give_nothing() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    let provider = registered_provider(&shell);
    shell.open_solution(&work_folder());
    let while_reading = (status_of(&shell, &provider, &work_path("a.txt")), shell.context.read(|app| (provider.changed_files)(app)));
    shell.answer_next(RepositoryReading::NoRepository).expect("the read is wanted");

    // Act
    let without_repository = (status_of(&shell, &provider, &work_path("a.txt")), shell.context.read(|app| (provider.changed_files)(app)));

    // Assert
    assert_eq!(while_reading, (None, None));
    assert_eq!(without_repository, (None, None));
}

/// Covers GITLINK-022 and GITLINK-024: a repository with nothing changed is ready with no changed files, and its files show the padlock.
#[test]
fn changed_files_when_the_repository_is_clean_should_be_ready_and_empty() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(Vec::new()),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let provider = registered_provider(&shell);

    // Act
    let changed = shell.context.read(|app| (provider.changed_files)(app));
    let status = status_of(&shell, &provider, &work_path("src/Clean.cs"));

    // Assert
    assert_eq!(changed.as_ref().map(|paths| paths.len()), Some(0), "the provider is ready with nothing to show");
    assert_eq!(status, Some(TreeStatus::Unchanged));
}

/// Covers GITLINK-020, GITLINK-021 and GITLINK-024: the changed files are those of every section, once each, as absolute paths, and never the ignored ones.
#[test]
fn changed_files_when_called_should_give_the_absolute_paths_of_every_changed_file_once() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![
            changed("a.txt", ChangeSection::Staged, ChangeKind::Modified),
            changed("a.txt", ChangeSection::Changes, ChangeKind::Modified),
            changed("src/b.txt", ChangeSection::Changes, ChangeKind::Added),
            changed("conflict.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothAdded)),
        ]),
        ignored_files: Override::Fixed(vec![RepositoryPath::from_bytes(b"ignored.log".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let provider = registered_provider(&shell);

    // Act
    let changed = shell.context.read(|app| (provider.changed_files)(app));

    // Assert
    let expected: Arc<[PathBuf]> = Arc::from([work_path("a.txt"), work_path("src/b.txt"), work_path("conflict.txt")]);
    let sorted = |paths: &Arc<[PathBuf]>| -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = paths.iter().cloned().collect();
        paths.sort();
        paths
    };
    let changed = changed.expect("the repository is ready");
    assert_eq!(sorted(&changed), sorted(&expected));
}

/// Covers GITLINK-025: a file's Git submenu holds Commit or Stash..., Stage or Unstage, Undo Changes, a line, View History, Compare with Unmodified...,
/// Blame (Annotate), a line and Ignore and Untrack item, each with the file's path where it takes one.
#[test]
fn context_menu_rows_when_node_is_a_file_should_hold_the_rows_of_a_file_with_its_path() {
    // Arrange
    let shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);
    let path = work_path("src/Modified.cs");

    // Act
    let rows = menu_of(&shell, &provider, NodeKind::File(FileKind::CSharp), Some(&path));

    // Assert
    let text = command_path("src/Modified.cs");
    assert_eq!(
        steps(&rows),
        [
            Step::Command(COMMIT_OR_STASH),
            Step::WithPath(STAGE, text.clone()),
            Step::WithPath(UNDO_CHANGES, text.clone()),
            Step::Line,
            Step::WithPath(VIEW_FILE_HISTORY, text.clone()),
            Step::WithPath(COMPARE_WITH_UNMODIFIED, text.clone()),
            Step::WithPath(TOGGLE_ANNOTATE, text.clone()),
            Step::Line,
            Step::WithPath(IGNORE_AND_UNTRACK, text),
        ],
        "rows: {rows:?}"
    );
}

/// Covers GITLINK-025: a file that only has staged changes offers Unstage; one with changes to stage offers Stage.
#[test]
fn context_menu_rows_when_a_file_is_staged_or_changed_should_choose_unstage_or_stage() {
    // Arrange
    let shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);
    let cases = [
        ("only staged", work_path("src/Staged.cs"), UNSTAGE),
        ("staged and changed again", work_path("src/Modified.cs"), STAGE),
        ("untracked", work_path("src/NewUntracked.cs"), STAGE),
        ("in conflict", work_path("src/Clash.cs"), STAGE),
        ("clean", work_path("src/Clean.cs"), STAGE),
    ];

    // Act
    for (case, path, expected) in cases {
        let rows = menu_of(&shell, &provider, NodeKind::File(FileKind::CSharp), Some(&path));
        let stage = steps(&rows).into_iter().find(|step| matches!(step, Step::WithPath(STAGE | UNSTAGE, _)));

        // Assert
        assert_eq!(
            stage.map(|step| match step {
                Step::WithPath(id, _) | Step::Command(id) => id,
                Step::Line => "",
            }),
            Some(expected),
            "case: {case}"
        );
    }
    let staged_then_changed = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![
            changed("both.txt", ChangeSection::Staged, ChangeKind::Modified),
            changed("both.txt", ChangeSection::Changes, ChangeKind::Modified),
        ]),
        ..RepositorySnapshotOverrides::default()
    });
    let both_shell = GitShell::with_snapshot(&staged_then_changed).expect("the repository is read");
    let both_provider = registered_provider(&both_shell);

    // Act
    let rows = menu_of(&both_shell, &both_provider, NodeKind::File(FileKind::CSharp), Some(&work_path("both.txt")));

    // Assert
    assert!(steps(&rows).contains(&Step::WithPath(STAGE, command_path("both.txt"))), "rows: {rows:?}");
}

/// Covers GITLINK-025: for a folder, a project and the solution the rows act on everything under them, and the solution also offers Commit or Stash...
#[test]
fn context_menu_rows_when_node_is_a_folder_project_or_the_solution_should_act_on_what_is_under_it() {
    // Arrange
    let shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);
    let folder_rows = |relative: &str| menu_of(&shell, &provider, NodeKind::Folder, Some(&work_path(relative)));

    // Act
    let folder = folder_rows("src");
    let project = menu_of(&shell, &provider, NodeKind::Project(rustide_workspace::ProjectKind::CSharp), Some(&work_path("App/App.csproj")));
    let solution = menu_of(&shell, &provider, NodeKind::Solution, Some(&work_path("Shop.slnx")));
    let other = [
        menu_of(&shell, &provider, NodeKind::SolutionFolder, None),
        menu_of(&shell, &provider, NodeKind::Dependencies, None),
        menu_of(&shell, &provider, NodeKind::DependencyGroup(rustide_workspace::DependencyGroupKind::Packages), None),
    ];

    // Assert
    let file_text = |text: &str| text.to_owned();
    assert_eq!(
        steps(&folder),
        [
            Step::WithPath(STAGE, command_path("src")),
            Step::WithPath(UNDO_CHANGES, command_path("src")),
            Step::Line,
            Step::WithPath(VIEW_FILE_HISTORY, command_path("src")),
        ]
    );
    assert_eq!(
        steps(&project),
        [
            Step::WithPath(STAGE, file_text(&command_path("App"))),
            Step::WithPath(UNDO_CHANGES, command_path("App")),
            Step::Line,
            Step::WithPath(VIEW_FILE_HISTORY, command_path("App")),
        ]
    );
    assert_eq!(
        steps(&solution),
        [
            Step::Command(COMMIT_OR_STASH),
            Step::WithPath(STAGE, command_path("")),
            Step::WithPath(UNDO_CHANGES, command_path("")),
            Step::Line,
            Step::WithPath(VIEW_FILE_HISTORY, command_path("")),
        ]
    );
    assert_eq!(other.map(|rows| rows.len()), [0, 0, 0], "these nodes have no Git submenu rows");
}

/// Covers GITLINK-002: the provider follows the one Git state, so a read that is answered gives the new statuses and changed files, and tells the provider's
/// observers.
#[test]
fn change_when_the_repository_is_read_again_should_reach_the_provider() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    let provider = registered_provider(&shell);
    let service = shell.context.update(SolutionExplorerProviders::global);
    let notified = Rc::new(Cell::new(0_u32));
    let counted = Rc::clone(&notified);
    let subscription = shell.context.update(|app| app.observe(&service, move |_, _| counted.set(counted.get().saturating_add(1))));
    shell.open_solution(&work_folder());
    shell.answer_next(RepositoryReading::Ready(Box::new(repository()))).expect("the read is wanted");
    let before = notified.get();
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![changed("src/Clean.cs", ChangeSection::Changes, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });

    // Act
    let refreshed = shell.refresh();
    shell.answer_next(RepositoryReading::Ready(Box::new(snapshot))).expect("the refresh read is wanted");
    let status = status_of(&shell, &provider, &work_path("src/Clean.cs"));
    let old_status = status_of(&shell, &provider, &work_path("src/Modified.cs"));

    // Assert
    assert_eq!(refreshed, rustide_commands::CommandOutcome::Completed);
    assert!(notified.get() > before, "the providers' observers heard of the new state");
    assert_eq!(status, Some(TreeStatus::Modified));
    assert_eq!(old_status, Some(TreeStatus::Unchanged));
    drop(subscription);
}

/// Covers GITLINK-002: the provider is registered under the identifier `git` and observes the Git service.
#[test]
fn provider_when_registered_should_have_the_identifier_git_and_hear_of_changes_of_git() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    let provider = registered_provider(&shell);
    let service = shell.context.update(SolutionExplorerProviders::global);
    let ticks = Rc::new(Cell::new(0_u32));
    let counted = Rc::clone(&ticks);
    let observed = shell.context.update(|app| app.observe(&service, move |_, _| counted.set(counted.get().saturating_add(1))));
    shell.open_solution(&work_folder());
    let before = ticks.get();

    // Act
    shell.answer_next(RepositoryReading::Ready(Box::new(repository()))).expect("the read is wanted");

    // Assert
    assert_eq!(provider.id, "git");
    assert!(ticks.get() > before, "the provider's subscription told the providers when Git changed");
    drop(observed);
}
