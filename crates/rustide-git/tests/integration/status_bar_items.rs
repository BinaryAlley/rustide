//! Behavior tests for what the status bar shows of Git (specs/git/status-bar.md), read as automation reads it and drawn in a headless main window.

use std::rc::Rc;

use gpui::{px, size};
use rustide_commands::CommandId;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, CommitCounts, ConflictKind, FollowedBranch, GitMessage, GitVersion, OngoingOperation, OngoingOperationKind,
    RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{
    CommandDispatcher, GroupPlace, StateRegistry, StatusBarGroup, StatusBarItem, StatusBarSide, StatusMessage, ToolWindowId, register_shell_states,
    register_status_bar_group,
};
use serde_json::{Value, json};

use crate::{
    git_shell::{GitShell, changed, work_folder},
    git_window::GitWindow,
};

/// The item with the outgoing and incoming commits.
const COMMITS: &str = "git.commits";

/// The item with the number of changed files.
const CHANGED_FILES: &str = "git.changed-files";

/// The item with the branch.
const BRANCH: &str = "git.branch";

/// The item with the repository.
const REPOSITORY: &str = "git.repository";

/// The command that shows the Git Changes window.
const SHOW_CHANGES: &str = "view.git-changes";

/// The Git Changes window.
const CHANGES_WINDOW: ToolWindowId = ToolWindowId::new("git-changes");

/// The items as they are drawn, left to right.
const DRAWN: [&str; 4] = ["git.commits-status-bar-item", "git.changed-files-status-bar-item", "git.branch-status-bar-item", "git.repository-status-bar-item"];

/// What a test chooses about the repository. Everything else is as in the example of the spec.
struct Shown<'text> {
    /// The branch, or `None` when a commit is checked out.
    branch: Option<&'text str>,
    /// The branch on the server it follows.
    followed: Option<FollowedBranch>,
    /// The outgoing and incoming commits, or `None` without a server.
    commits: Option<(u64, u64)>,
    /// What is in progress.
    ongoing: Option<OngoingOperation>,
    /// The changed files.
    files: Vec<ChangedFile>,
}

impl Default for Shown<'_> {
    fn default() -> Self {
        Self { branch: Some("feature/cart-total"), followed: Some(following()), commits: Some((3, 0)), ongoing: None, files: files(12) }
    }
}

impl Shown<'_> {
    /// Returns the repository `Shop` in this state.
    fn snapshot(self) -> RepositorySnapshot {
        let mut snapshot_fixture = RepositorySnapshotFixture::default();
        snapshot_fixture.create_with(RepositorySnapshotOverrides {
            top_folder: Override::Fixed(work_folder()),
            branch: Override::Fixed(self.branch.map(str::to_owned)),
            commit: Override::Fixed(Some(COMMIT.to_owned())),
            followed_branch: Override::Fixed(self.followed),
            commit_counts: Override::Fixed(self.commits.map(|(outgoing, incoming)| CommitCounts { outgoing, incoming })),
            ongoing_operation: Override::Fixed(self.ongoing),
            files: Override::Fixed(self.files),
            ..RepositorySnapshotOverrides::default()
        })
    }
}

/// The commit that is checked out.
const COMMIT: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";

/// Returns the branch on the server that the branch of the example follows.
fn following() -> FollowedBranch {
    FollowedBranch { name: "origin/feature/cart-total".to_owned(), is_gone: false }
}

/// Returns `count` files with changes that are not staged.
fn files(count: usize) -> Vec<ChangedFile> {
    (0..count).map(|index| changed(format!("{index:05}.txt"), ChangeSection::Changes, ChangeKind::Modified)).collect()
}

/// Returns the shell with the states of the status bar, whose repository was read once and is as `shown`.
///
/// # Errors
///
/// Returns why that could not be set up.
fn shell_with(shown: Shown<'_>) -> Result<GitShell, String> {
    let shell = GitShell::with_snapshot(&shown.snapshot())?;
    add_states(&shell)?;
    Ok(shell)
}

/// Registers the states of the shell, of which one is that of the status bar.
///
/// # Errors
///
/// Returns the state that is registered already.
fn add_states(shell: &GitShell) -> Result<(), String> {
    shell.context.update(|app| register_shell_states(app, &shell.solution)).map_err(str::to_owned)
}

/// Returns the items of the status bar, left to right.
fn items(shell: &GitShell) -> Vec<Value> {
    let state = shell.context.read(|app| StateRegistry::read(app, "shell.status-bar")).unwrap_or_default();
    state.get("items").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the ids of the items of the status bar, left to right.
fn ids(shell: &GitShell) -> Vec<String> {
    items(shell).iter().filter_map(|item| item.get("id")?.as_str().map(str::to_owned)).collect()
}

/// Returns the text of `field` of the item `id`, or `None` when the item is not shown.
fn text_of(shell: &GitShell, id: &str, field: &str) -> Option<String> {
    items(shell).iter().find(|item| item.get("id") == Some(&json!(id)))?.get(field)?.as_str().map(str::to_owned)
}

/// Covers GITBAR-001, GITBAR-002, GITBAR-006, GITBAR-012, GITBAR-014 and GITBAR-021 with the example of the spec. Nothing registers the window that the
/// changed files open here, so it says that its command is not implemented; the commits open their menu since stage 4, and the branch and repository pickers
/// work.
#[test]
fn status_bar_when_the_repository_was_read_should_show_the_four_items_in_their_order() {
    // Arrange
    let shell = shell_with(Shown::default()).expect("the repository is read");
    let fields = ["id", "side", "text", "command", "isImplemented"];

    // Act
    let items = items(&shell);

    // Assert
    let shown: Vec<Vec<Value>> = items.iter().map(|item| fields.iter().map(|field| item.get(*field).cloned().unwrap_or_default()).collect()).collect();
    assert_eq!(
        json!(shown),
        json!([
            [COMMITS, "right", "3 / 0", "view.git-repository", true],
            [CHANGED_FILES, "right", "12", SHOW_CHANGES, false],
            [BRANCH, "right", "feature/cart-total", "git.show-branch-picker", true],
            [REPOSITORY, "right", "Shop", "git.show-repository-picker", true],
        ])
    );
    assert_eq!(text_of(&shell, COMMITS, "tooltip").as_deref(), Some("3 outgoing and 0 incoming commits"));
    assert_eq!(text_of(&shell, CHANGED_FILES, "tooltip").as_deref(), Some("12 changed files"));
    assert_eq!(text_of(&shell, REPOSITORY, "tooltip"), Some(format!("Repository: {}", work_folder().display())));
}

/// Covers GITBAR-003 and GITBAR-006: each number stops at 99 on its own, and the tooltip has the exact ones, with the words that go with them.
#[test]
fn status_bar_when_there_are_more_than_99_should_shorten_each_number_and_tell_it_in_the_tooltip() {
    // Arrange
    let cases = [
        ((0, 0), 0, ["0 / 0", "0"], ["0 outgoing and 0 incoming commits", "0 changed files"]),
        ((1, 0), 1, ["1 / 0", "1"], ["1 outgoing and 0 incoming commits", "1 changed file"]),
        ((0, 1), 2, ["0 / 1", "2"], ["0 outgoing and 1 incoming commit", "2 changed files"]),
        ((99, 99), 99, ["99 / 99", "99"], ["99 outgoing and 99 incoming commits", "99 changed files"]),
        ((100, 0), 100, ["99+ / 0", "99+"], ["100 outgoing and 0 incoming commits", "100 changed files"]),
        ((5, 1_234), 1_234, ["5 / 99+", "99+"], ["5 outgoing and 1234 incoming commits", "1234 changed files"]),
    ];

    for ((outgoing, incoming), file_count, expected_texts, expected_tooltips) in cases {
        let shell = shell_with(Shown { commits: Some((outgoing, incoming)), files: files(file_count), ..Shown::default() }).expect("the repository is read");

        // Act
        let texts = [COMMITS, CHANGED_FILES].map(|id| text_of(&shell, id, "text"));
        let tooltips = [COMMITS, CHANGED_FILES].map(|id| text_of(&shell, id, "tooltip"));

        // Assert
        let shown = [texts, tooltips].map(|pair| pair.map(Option::unwrap_or_default));
        assert_eq!(shown, [expected_texts, expected_tooltips].map(|pair| pair.map(str::to_owned)), "case: {outgoing} / {incoming}, {file_count}");
    }
}

/// Covers GITBAR-002 and GITCONFLICT-010: a file counts once, whatever sections it is in, also while others are staged.
#[test]
fn status_bar_when_files_are_in_several_sections_should_count_each_file_once() {
    // Arrange
    let files = vec![
        changed("a.txt", ChangeSection::Staged, ChangeKind::Modified),
        changed("a.txt", ChangeSection::Changes, ChangeKind::Modified),
        changed("b.txt", ChangeSection::Changes, ChangeKind::Added),
        changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified)),
    ];

    // Act
    let shell = shell_with(Shown { files, ..Shown::default() }).expect("the repository is read");

    // Assert
    assert_eq!(text_of(&shell, CHANGED_FILES, "text").as_deref(), Some("3"));
}

/// Covers GITBAR-005 and GITBAR-006: only a name of more than 40 characters is shortened, in its middle, and the tooltip has all of it.
#[test]
fn status_bar_when_a_branch_name_is_long_should_shorten_it_in_the_middle() {
    // Arrange
    let of_40 = format!("feature/{}end", "é".repeat(29));
    let of_41 = format!("feature/{}end", "é".repeat(30));
    let very_long = format!("feature/{}end", "long".repeat(50));

    for (name, is_shortened) in [(of_40, false), (of_41, true), (very_long, true)] {
        let shell = shell_with(Shown { branch: Some(&name), ..Shown::default() }).expect("the repository is read");

        // Act
        let text = text_of(&shell, BRANCH, "text").unwrap_or_default();
        let tooltip = text_of(&shell, BRANCH, "tooltip").unwrap_or_default();

        // Assert
        if is_shortened {
            assert!(text.starts_with("feature/") && text.contains("...") && text.ends_with("end"), "case: {name}, text: {text}");
            assert_eq!(text.chars().count(), 40, "case: {name}, text: {text}");
        } else {
            assert_eq!(text, name);
        }
        assert_eq!(tooltip.lines().next(), Some(format!("Branch: {name}").as_str()));
    }
}

/// Covers GITBAR-005 and GITBAR-006: the second line says which branch on the server it follows, if any. Without a branch the short id of the commit stands
/// there, and the tooltip has the whole one.
#[test]
fn status_bar_when_the_branch_follows_one_or_none_should_say_so_in_the_tooltip() {
    // Arrange
    let gone = FollowedBranch { is_gone: true, ..following() };
    let on_a_branch = "Branch: feature/cart-total";
    let on_a_commit = format!("Commit: {COMMIT}");
    let cases = [
        (Some("feature/cart-total"), Some(following()), [on_a_branch, "Follows origin/feature/cart-total"]),
        (Some("feature/cart-total"), Some(gone), [on_a_branch, "Follows origin/feature/cart-total, which is no longer on the server"]),
        (Some("feature/cart-total"), None, [on_a_branch, "Not on a server yet"]),
        (None, None, [&on_a_commit, "Not on a branch"]),
    ];

    for (branch, followed, expected) in cases {
        let shell = shell_with(Shown { branch, followed, ..Shown::default() }).expect("the repository is read");

        // Act
        let (text, tooltip) = (text_of(&shell, BRANCH, "text"), text_of(&shell, BRANCH, "tooltip").unwrap_or_default());

        // Assert
        assert_eq!(tooltip.lines().collect::<Vec<_>>(), expected);
        assert_eq!(text.as_deref(), branch.or(Some("1a2b3c4d")));
    }
}

/// Covers the edge case of an operation in progress, also with a name that is too long: what is in progress can always be read. Git has no
/// branch checked out while it rebases, so the item names the branch that is being rebased.
#[test]
fn status_bar_when_an_operation_is_in_progress_should_name_it_after_the_branch() {
    // Arrange
    let long = format!("feature/{}end", "long".repeat(50));
    let cases = [
        (OngoingOperationKind::Merge, " (merging)"),
        (OngoingOperationKind::CherryPick, " (cherry-picking)"),
        (OngoingOperationKind::Revert, " (reverting)"),
        (OngoingOperationKind::Rebase, " (rebasing)"),
    ];

    for (kind, suffix) in cases {
        let shown = |name: &str| {
            let operation = OngoingOperation { kind, step: None, current: name.to_owned(), incoming: "main".to_owned() };
            let branch = (kind != OngoingOperationKind::Rebase).then_some(name);
            shell_with(Shown { branch, ongoing: Some(operation), ..Shown::default() })
        };
        let shells = ["feature/cart-total", &long].map(|name| shown(name).expect("the repository is read"));

        // Act
        let [short_text, long_text] = shells.map(|shell| text_of(&shell, BRANCH, "text").unwrap_or_default());

        // Assert
        assert_eq!(short_text, format!("feature/cart-total{suffix}"));
        let name = long_text.strip_suffix(suffix).unwrap_or_default();
        assert!(name.starts_with("feature/") && name.contains("...") && name.ends_with("end"), "case: {kind:?}, text: {long_text}");
        assert!(name.chars().count() <= 40, "case: {kind:?}, text: {long_text}");
    }
}

/// Covers GITBAR-006 and GITBAR-021: both pickers have their names and shortcuts and both work.
#[test]
fn create_when_called_should_register_the_pickers_with_their_names_and_shortcuts() {
    // Arrange
    let shell = GitShell::new().expect("the service is created");
    let expected =
        [("git.show-branch-picker", "Show Branch Picker", "Ctrl+Alt+F3", true), ("git.show-repository-picker", "Show Repository Picker", "Ctrl+Alt+F4", true)];

    for (id, label, shortcut, is_implemented_expected) in expected {
        // Act
        let (command, implemented) =
            shell.context.read(|app| (CommandDispatcher::command(app, CommandId::new(id)), CommandDispatcher::is_implemented(app, CommandId::new(id))));

        // Assert
        let registered = command.expect("the command is registered");
        assert_eq!((registered.label, registered.shortcut, implemented), (label, Some(shortcut), is_implemented_expected), "case: {id}");
    }
}

/// Covers the edge case of a repository without remotes: there is nothing to be ahead of or behind.
#[test]
fn status_bar_when_there_is_no_remote_should_leave_out_the_commits() {
    // Act
    let shell = shell_with(Shown { followed: None, commits: None, ..Shown::default() }).expect("the repository is read");

    // Assert
    assert_eq!(ids(&shell), [CHANGED_FILES, BRANCH, REPOSITORY]);
}

/// Covers GITBAR-001, GITBAR-016 and GITBASE-004: none of the items shows without a usable repository or before the first state was read.
#[test]
fn status_bar_when_no_repository_can_be_used_should_show_none_of_the_items() {
    // Arrange
    let version = GitVersion::parse("git version 2.10.2").expect("it is a version");
    let readings = [
        RepositoryReading::NoRepository,
        RepositoryReading::GitNotFound,
        RepositoryReading::GitTooOld { installed: version, needed: GitVersion::MINIMUM },
        RepositoryReading::Unreadable { message: GitMessage::from_output(b"fatal: no") },
    ];
    let mut shell = GitShell::new().expect("the service is created");
    add_states(&shell).expect("the states are new");
    let without_solution = ids(&shell);
    let mut while_reading = Vec::new();
    let mut after_reading = Vec::new();

    // Act
    for reading in readings {
        shell.open_solution(&work_folder());
        while_reading.extend(ids(&shell));
        shell.answer_next(reading).expect("the repository is read");
        after_reading.extend(ids(&shell));
        shell.close_solution();
    }
    shell.open_solution(&work_folder());
    shell.answer_next(RepositoryReading::Ready(Box::new(Shown::default().snapshot()))).expect("the repository is read");
    let with_repository = ids(&shell);
    shell.close_solution();
    let after_closing = ids(&shell);

    // Assert
    assert_eq!([without_solution, while_reading, after_reading, after_closing], [const { Vec::<String>::new() }; 4]);
    assert_eq!(with_repository, [COMMITS, CHANGED_FILES, BRANCH, REPOSITORY]);
}

/// Covers GITBAR-016, GITBASE-010 and GITBASE-015 in the main window: while the state is read again the old one stays, and then the new one is drawn by itself.
#[test]
fn render_when_the_state_is_read_again_should_keep_the_old_items_until_the_new_ones_are_there() {
    // Arrange
    let mut git = GitWindow::with_snapshot(&Shown::default().snapshot()).expect("the window opens");
    let [_, _, branch, _] = DRAWN;
    let at_first = git.bounds(branch);
    git.shell.refresh();

    // Act
    let while_reading = (git.bounds(branch), text_of(&git.shell, BRANCH, "text"));
    let longer = Shown { branch: Some("feature/cart-total-with-taxes"), ..Shown::default() };
    git.shell.answer_next(RepositoryReading::Ready(Box::new(longer.snapshot()))).expect("the repository is read");
    let afterwards = git.bounds(branch);

    // Assert
    let (before, after) = (at_first.expect("the branch is drawn"), afterwards.expect("the branch is still drawn"));
    assert_eq!(while_reading, (Some(before), Some("feature/cart-total".to_owned())));
    assert!(after.size.width > before.size.width, "the longer name is drawn: {before:?}, {after:?}");
}

/// Covers GITBAR-001, GITBAR-002, GITBAR-007 and GITBAR-014: what opens something has a triangle, red until it works, and every item gets the fill under the
/// pointer over the bar's full height.
#[test]
fn render_when_the_repository_was_read_should_draw_the_items_at_the_right_end() {
    // Arrange
    let mut git = GitWindow::with_snapshot(&Shown::default().snapshot()).expect("the window opens");
    let theme = Theme::dark();
    let (window_width, window_height) = git.window.update(|window, _| (window.viewport_size().width, window.viewport_size().height));
    let triangles = ["git.commits-status-bar-triangle", "git.branch-status-bar-triangle", "git.repository-status-bar-triangle"];

    // Act
    let drawn = DRAWN.map(|selector| git.bounds(selector));
    let changed_files_triangle = git.bounds("git.changed-files-status-bar-triangle");
    let triangle_places = triangles.map(|selector| git.bounds(selector));
    let washes = git.boxes_painted(theme.colors.not_implemented_icon_wash);
    let hover_fills = DRAWN.map(|selector| {
        git.point_at(selector);
        git.boxes_painted(theme.colors.status_bar_item_hover_fill)
    });

    // Assert
    let [Some(commits), Some(files), Some(branch), Some(repository)] = drawn else { panic!("something is not drawn: {drawn:?}") };
    let order = [commits, files, branch, repository];
    assert!(order.iter().zip(order.iter().skip(1)).all(|(left, right)| left.right() <= right.left()), "left to right: {order:?}");
    assert!(commits.left() > window_width / 2.0 && repository.right() <= window_width, "at the right end: {order:?}");
    assert_eq!(changed_files_triangle, None, "it opens no list");
    for (item, triangle) in [commits, branch, repository].into_iter().zip(triangle_places) {
        let place = triangle.expect("the triangle is drawn");
        assert!(place.left() > item.left() && place.right() <= item.right(), "in its item: {place:?}, {item:?}");
        assert!(!washes.iter().any(|wash| wash.intersects(&place)), "the triangle is not marked while its command works: {washes:?}");
    }
    for (item, fill) in order.into_iter().zip(hover_fills) {
        assert_eq!(fill, [item], "only the item under the pointer is filled, and all of it");
        assert_eq!((fill[0].size.height, fill[0].bottom()), (px(theme.metrics.status_bar_height.get()), window_height));
    }
}

/// Covers GITBAR-010, GITBAR-012, GITBAR-013 and GITBAR-014: a click on the changed files shows the window as soon as there is one, the commits open their
/// menu, the branch and repository items open their pickers, and none of them says that it does nothing yet.
#[test]
fn click_when_an_item_is_clicked_should_show_the_changes_or_say_that_nothing_is_there_yet() {
    // Arrange
    let mut git = GitWindow::with_snapshot(&Shown::default().snapshot()).expect("the window opens");
    let is_implemented = |shown: &GitWindow| {
        items(&shown.shell).iter().find(|item| item.get("id") == Some(&json!(CHANGED_FILES))).and_then(|item| item.get("isImplemented")).cloned()
    };
    let before = is_implemented(&git);
    git.add_stand_in(CHANGES_WINDOW, SHOW_CHANGES).expect("there is no such window yet");
    let after = is_implemented(&git);
    let was_open = git.is_open(CHANGES_WINDOW);
    let [commits, changed_files, branch, repository] = DRAWN;

    // Act
    let commits_clicked = git.click(commits);
    let commits_message = git.state("shell.status-bar").get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    // The menu that the commits open covers the window until it is dismissed (GITBAR-012), so Esc comes before the next click.
    git.window.simulate_keystrokes("escape");
    git.window.run_until_parked();
    git.shell.context.update(|app| StatusMessage::set(app, "untouched"));
    let was_branch_drawn = git.click(branch);
    let branch_message = git.state("shell.status-bar").get("text").and_then(Value::as_str).unwrap_or_default().to_owned();
    let was_picker_open = git.state("git.branches").get("isPickerOpen").cloned();
    let was_open_then = git.is_open(CHANGES_WINDOW);
    git.shell.run("git.close-branch-picker", &[]);
    git.click(changed_files);
    git.click(repository);
    let is_picker_open = git.state("git.repositories").get("isPickerOpen") == Some(&json!(true));

    // Assert
    assert_eq!((before, after), (Some(json!(false)), Some(json!(true))), "the mark goes with the command");
    assert!(commits_clicked && !commits_message.contains("not available"), "the commits open their menu since stage 4: {commits_message}");
    assert!(was_branch_drawn, "the branch item is drawn");
    assert_eq!(branch_message, "untouched", "the branch item opens the picker and says nothing");
    assert_eq!(was_picker_open, Some(json!(true)));
    assert_eq!((was_open, was_open_then, git.is_open(CHANGES_WINDOW)), (false, false, true));
    assert!(is_picker_open, "the repository item opens the repository picker");
}

/// Covers the edge case of a narrow window: the items leave one after the other, the branch last, and all before what belongs to something that runs.
#[test]
fn render_when_the_window_gets_narrower_should_leave_the_branch_out_last() {
    // Arrange
    let git = GitWindow::with_snapshot(&Shown::default().snapshot()).expect("the window opens");
    let running = StatusBarGroup {
        id: "test.running",
        side: StatusBarSide::Running,
        place: GroupPlace::new(100),
        items: Rc::new(|_| vec![StatusBarItem::new("something that runs").with_id("test.running").with_priority(100)]),
    };
    git.shell.context.update(|app| register_status_bar_group(app, running)).expect("the id is new");
    let mut leaving: Vec<String> = Vec::new();

    // Act
    for steps in (2_u16..=100).rev() {
        git.window.simulate_resize(size(px(f32::from(steps) * 8.0), px(600.0)));
        git.window.run_until_parked();
        for item in items(&git.shell).iter().filter(|item| item.get("isLeftOut") == Some(&json!(true))) {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
            if !leaving.contains(&id) {
                leaving.push(id);
            }
        }
    }
    git.window.simulate_resize(size(px(1_200.0), px(600.0)));
    git.window.run_until_parked();

    // Assert
    assert_eq!(leaving, [COMMITS, CHANGED_FILES, REPOSITORY, BRANCH, "test.running"]);
    assert!(items(&git.shell).iter().all(|item| item.get("isLeftOut").is_none()), "they come back with the room");
}
