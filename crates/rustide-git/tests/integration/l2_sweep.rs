//! Integration tests for Git's provider of the Solution Explorer, added in the sweep of stage L2 (specs/git/connections-to-other-features.md, GITBASE-004
//! and GITLINK-001, GITLINK-002, GITLINK-020 and GITLINK-025).

use std::path::Path;

use rustide_commands::MenuItem;
use rustide_git::{
    ChangeKind, ChangeSection, ConflictKind, RepositoryPath, RepositoryReading,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides, TestRepository},
};
use rustide_platform::DISKS_USUALLY_IGNORE_CASE;
use rustide_testkit::Override;
use rustide_user_interface::{SolutionExplorerProvider, SolutionExplorerProviders, TreeMenuNode, TreeStatus};
use rustide_workspace::{FileKind, NodeKind, ProjectKind};

use crate::git_shell::{GitShell, changed, work_folder, work_path};

/// The identifier of the command that stages a file (GITCHANGES-060).
const STAGE: &str = "git.stage";

/// The identifier of the command that unstages a file (GITCHANGES-061).
const UNSTAGE: &str = "git.unstage";

/// The identifier of the command that undoes a file's changes (GITCHANGES-062).
const UNDO_CHANGES: &str = "git.undo-changes";

/// The identifier of the command that shows a file's history (GITCHANGES-083).
const VIEW_FILE_HISTORY: &str = "git.view-file-history";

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

/// Returns the command identifier of every row that is a command, with its path argument when it carries one.
fn command_rows(items: &[MenuItem]) -> Vec<(&'static str, Option<String>)> {
    items
        .iter()
        .filter_map(|item| match item {
            MenuItem::CommandRow(row) => Some((row.command.as_str(), row.arguments.get("path").map(str::to_owned))),
            MenuItem::Command(id) | MenuItem::DisabledCommand(id) => Some((id.as_str(), None)),
            MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => None,
        })
        .collect()
}

/// Returns the absolute path text that commands take for `relative`, below the repository's top folder.
fn command_path(relative: &str) -> String {
    format!("{}/{}", work_folder().to_string_lossy(), relative)
}

/// Returns the repository of the tests with one changed file of each state a file can have, an ignored file and an ignored folder.
fn repository() -> rustide_git::RepositorySnapshot {
    let mut files = vec![
        changed("src/Modified.cs", ChangeSection::Changes, ChangeKind::Modified),
        changed("src/Staged.cs", ChangeSection::Staged, ChangeKind::Modified),
        changed("src/NewStaged.cs", ChangeSection::Staged, ChangeKind::Added),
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

/// Covers GITLINK-020: where disks ignore case, another spelling of a file's path names the same file, with its state and whether it is ignored.
#[test]
fn file_status_when_a_path_differs_only_in_case_should_give_the_files_state() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![
            changed("src/Modified.cs", ChangeSection::Changes, ChangeKind::Modified),
            changed("src/Staged.cs", ChangeSection::Staged, ChangeKind::Modified),
            changed("conflict.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified)),
        ]),
        ignored_folders: Override::Fixed(vec![RepositoryPath::from_bytes(b"bin".to_vec())]),
        ignored_files: Override::Fixed(vec![RepositoryPath::from_bytes(b"src/Ignored.log".to_vec())]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let provider = registered_provider(&shell);
    let cases = [
        ("modified file", work_path("SRC/MODIFIED.CS"), TreeStatus::Modified),
        ("staged file", work_path("SRC/STAGED.CS"), TreeStatus::Modified),
        ("conflicted file", work_path("CONFLICT.TXT"), TreeStatus::InConflict),
        ("ignored file", work_path("SRC/IGNORED.LOG"), TreeStatus::Ignored),
        ("file in an ignored folder", work_path("BIN/output.dll"), TreeStatus::Ignored),
    ];

    // Act
    let statuses: Vec<Option<TreeStatus>> = cases.iter().map(|(_, path, _)| status_of(&shell, &provider, path)).collect();

    // Assert
    for ((case, _, expected), status) in cases.into_iter().zip(statuses) {
        let wanted = if DISKS_USUALLY_IGNORE_CASE { Some(expected) } else { Some(TreeStatus::Unchanged) };
        assert_eq!(status, wanted, "case: {case}");
    }
}

/// Covers GITLINK-025: where disks ignore case, a file with only staged changes offers Unstage even when the tree spells its path in another case.
#[test]
fn context_menu_rows_when_a_staged_file_differs_only_in_case_should_choose_unstage() {
    // Arrange
    let snapshot = RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(work_folder()),
        files: Override::Fixed(vec![changed("src/Staged.cs", ChangeSection::Staged, ChangeKind::Modified)]),
        ..RepositorySnapshotOverrides::default()
    });
    let shell = GitShell::with_snapshot(&snapshot).expect("the repository is read");
    let provider = registered_provider(&shell);
    let path = work_path("SRC/STAGED.CS");

    // Act
    let rows = menu_of(&shell, &provider, NodeKind::File(FileKind::CSharp), Some(&path));
    let action = command_rows(&rows).into_iter().find(|(command, _)| matches!(*command, STAGE | UNSTAGE)).map(|(command, _)| command);

    // Assert
    let expected = if DISKS_USUALLY_IGNORE_CASE { Some(UNSTAGE) } else { Some(STAGE) };
    assert_eq!(action, expected, "rows: {rows:?}");
}

/// Covers GITBASE-004, GITLINK-001 and GITLINK-025: without a usable repository the Git submenu has no rows, as if the Git feature did not exist.
#[test]
fn context_menu_rows_when_no_repository_is_usable_should_be_empty() {
    // Arrange
    let mut shell = GitShell::new().expect("the service can be created");
    let provider = registered_provider(&shell);
    let nodes = [
        (NodeKind::File(FileKind::CSharp), work_path("src/Modified.cs")),
        (NodeKind::Folder, work_path("src")),
        (NodeKind::Project(ProjectKind::CSharp), work_path("App/App.csproj")),
        (NodeKind::Solution, work_path("Shop.slnx")),
    ];
    let counts = |git: &GitShell| -> Vec<usize> { nodes.iter().map(|(kind, path)| menu_of(git, &provider, *kind, Some(path.as_path())).len()).collect() };
    let without_solution = counts(&shell);
    shell.open_solution(&work_folder());
    let while_reading = counts(&shell);
    shell.answer_next(RepositoryReading::NoRepository).expect("the read is wanted");

    // Act
    let without_repository = counts(&shell);

    // Assert
    assert_eq!(without_solution, [0, 0, 0, 0], "no solution is open");
    assert_eq!(while_reading, [0, 0, 0, 0], "the first state is still being read");
    assert_eq!(without_repository, [0, 0, 0, 0], "the solution is in no repository");
}

/// Covers GITLINK-001 and GITLINK-002: the provider does not keep the Git service alive, and answers nothing once the service is gone.
#[test]
fn file_status_when_the_git_service_was_dropped_should_give_nothing() {
    // Arrange
    let mut shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);
    let path = work_path("src/Modified.cs");
    shell.service = None;
    shell.context.run_until_parked();

    // Act
    let (status, changed_files, rows) = shell.context.read(|app| {
        (
            (provider.file_status)(&path, app),
            (provider.changed_files)(app),
            (provider.context_menu_rows)(TreeMenuNode { kind: NodeKind::File(FileKind::CSharp), path: Some(&path) }, app),
        )
    });

    // Assert
    assert_eq!(status, None, "no status once the service is gone");
    assert_eq!(changed_files.map(|paths| paths.len()), None, "no changed files once the service is gone");
    assert!(rows.is_empty(), "no menu rows once the service is gone: {rows:?}");
}

/// Covers GITLINK-020: a file in an ignored folder shows as ignored however many ignored folders the repository has.
#[test]
fn file_status_when_more_than_a_thousand_folders_are_ignored_should_still_give_ignored() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.write(".gitignore", "bin/\n").expect("the repository is writable");
    for index in 1..=1001_u32 {
        repository.write(&format!("p{index:04}/bin/out.dll"), "x").expect("the repository is writable");
    }
    let mut shell = GitShell::with_program(&repository.program()).expect("the service can be created");
    let provider = registered_provider(&shell);
    shell.open_solution(&repository.folder());
    shell.finish_reading();

    // Act
    let status = status_of(&shell, &provider, &repository.path("p1001/bin/out.dll"));

    // Assert
    assert_eq!(status, Some(TreeStatus::Ignored), "the file lies in a folder that Git ignores");
}

/// Covers GITLINK-025: a Properties folder, a wwwroot folder and a failed project offer the rows of the folder that holds them.
#[test]
fn context_menu_rows_when_node_is_a_special_folder_or_a_failed_project_should_act_on_its_folder() {
    // Arrange
    let shell = GitShell::with_snapshot(&repository()).expect("the repository is read");
    let provider = registered_provider(&shell);
    let expected = |folder: &str| vec![(STAGE, command_path(folder)), (UNDO_CHANGES, command_path(folder)), (VIEW_FILE_HISTORY, command_path(folder))];

    // Act
    let properties = command_rows(&menu_of(&shell, &provider, NodeKind::PropertiesFolder, Some(&work_path("App/Properties"))));
    let web_root = command_rows(&menu_of(&shell, &provider, NodeKind::WebRootFolder, Some(&work_path("App/wwwroot"))));
    let failed = command_rows(&menu_of(&shell, &provider, NodeKind::FailedProject, Some(&work_path("App/App.csproj"))));

    // Assert
    for (folder, rows) in [("App/Properties", properties), ("App/wwwroot", web_root), ("App", failed)] {
        let wanted: Vec<(&str, Option<String>)> = expected(folder).into_iter().map(|(command, path)| (command, Some(path))).collect();
        assert_eq!(rows, wanted, "folder: {folder}");
    }
}
