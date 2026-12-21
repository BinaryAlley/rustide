//! Behavior tests for the parts of the Git Changes window above its sections: the branch, the line below it, the message box and the Commit button
//! (specs/git/git-changes.md, GITCHANGES-001, GITCHANGES-002, GITCHANGES-010 and GITCHANGES-020 to GITCHANGES-040).

use std::time::Duration;

use gpui::{AppContext as _, MouseButton, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_git::{
    COMMIT_ALL_INCLUDES_NEW_FILES, ChangeKind, ChangeSection, CommitCounts, CommitScope, GitMessage, GitOperation, GitVersion, OngoingOperation,
    OngoingOperationKind, OperationOutcome, OperationStep, RepositoryReading, RepositorySnapshot, fixtures::RepositorySnapshotOverrides,
    register_git_changes_window,
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DockingService, EditTarget, SettingsRegistry, StateRegistry};
use serde_json::{Value, json};

use crate::{
    changes_window::{
        BRANCH_BOX, COMMIT_BUTTON, COMMIT_MENU_BUTTON, ChangesWindow, DONE, LINK, MESSAGE_BOX, MESSAGE_PLACEHOLDER, MESSAGE_SCROLL_BAR, SHOW, TEXT, WINDOW,
        entries, in_conflict, modified, snapshot_of, snapshot_with, staged,
    },
    git_shell::{GitShell, changed, work_folder, work_path},
};

/// Returns the title of the tool window and the text of its tab.
fn titles(changes: &ChangesWindow) -> [Option<String>; 2] {
    let docking = changes.git.state("shell.docking");
    let windows = docking.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    let window = windows.into_iter().find(|window| window.get("id") == Some(&json!(WINDOW.as_str()))).unwrap_or_default();
    ["title", "tabTitle"].map(|field| window.get(field).and_then(Value::as_str).map(str::to_owned))
}

/// Returns the message and the scope of the commit that was started, if one was.
fn started_commit(changes: &ChangesWindow) -> Option<(String, CommitScope)> {
    let operation = changes.git.shell.next_operation()?;
    if let GitOperation::Commit { message, scope } = operation.operation() { Some((message.clone(), *scope)) } else { None }
}

/// Covers GITCHANGES-001: the title names the repository, and the tab does not.
#[test]
fn title_when_a_repository_is_shown_should_name_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(Vec::new()).expect("the window opens");

    // Act
    let with_repository = titles(&changes);
    changes.git.shell.close_solution();
    let without_repository = titles(&changes);

    // Assert
    assert_eq!(with_repository, [Some("Git Changes - Shop".to_owned()), Some("Git Changes".to_owned())]);
    assert_eq!(without_repository, [const { "Git Changes" }; 2].map(|text| Some(text.to_owned())));
}

/// Covers GITCHANGES-002 and GITBAR-010: the command shows the window, also after it was closed, and what is typed then is the message.
#[test]
fn show_when_run_should_put_the_focus_into_the_message_box() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.run("window.close-tool-window", &[("toolWindow", WINDOW.as_str())]);
    let was_open = changes.git.is_open(WINDOW);

    // Act
    let outcome = changes.run(SHOW, &[]);
    changes.type_text("Fix");
    changes.run("git.select-change", &[]);
    changes.click_row("changes", 1);
    changes.press("ctrl-0 ctrl-g");
    changes.type_text(" it");

    // Assert
    assert_eq!((was_open, outcome, changes.git.is_open(WINDOW)), (false, CommandOutcome::Completed, true));
    assert!(changes.message().contains("Fix") && changes.message().contains(" it"), "message: {}", changes.message());
}

/// Returns a file that was changed and one that is new, neither of them staged.
fn sample() -> Vec<rustide_git::ChangedFile> {
    vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added), modified("one.txt")]
}

/// Covers GITCHANGES-010 and GITBASE-004: without a usable repository the window has a text and a link instead of its controls.
#[test]
fn window_when_there_is_no_usable_repository_should_say_why_and_what_can_be_done() {
    // Arrange
    let installed = GitVersion::parse("git version 2.10.2").expect("it is a version");
    let needed = GitVersion::MINIMUM;
    let too_old = format!("Rustide needs Git {needed} or later. This computer has {installed}.");
    let message = GitMessage::from_output(b"fatal: detected dubious ownership in repository");
    let cases = [
        (None, "Open a solution to see its changes.", Some(("Open a Project or Solution", "file.open-project-solution"))),
        (Some(RepositoryReading::NoRepository), "This solution is not in a Git repository.", Some(("Create Git Repository...", ""))),
        (Some(RepositoryReading::GitNotFound), "Git was not found on this computer. Install it, then choose Try Again.", Some(("Try Again", "git.refresh"))),
        (Some(RepositoryReading::GitTooOld { installed, needed }), &*too_old, Some(("Try Again", "git.refresh"))),
        (Some(RepositoryReading::Unreadable { message }), "The repository could not be read.", Some(("Try Again", "git.refresh"))),
    ];

    for (reading, expected, link) in cases {
        let mut changes = ChangesWindow::new(GitShell::new().expect("the service is created")).expect("the window opens");
        let is_creating = matches!(reading, Some(RepositoryReading::NoRepository));
        let is_unreadable = matches!(reading, Some(RepositoryReading::Unreadable { .. }));
        if let Some(answer) = reading {
            changes.git.shell.open_solution(&work_folder());
            changes.git.shell.answer_next(answer).expect("the repository is read");
        }

        // Act
        let (text, sections) = (changes.text("/text"), changes.sections());
        let shown_link = link.map(|_| (changes.text("/link/label"), changes.text("/link/command"), changes.field("/link/isImplemented")));
        let drawn = [TEXT, LINK, BRANCH_BOX, MESSAGE_BOX, COMMIT_BUTTON].map(|selector| changes.is_drawn(selector));

        // Assert
        assert!(text.starts_with(expected), "expected: {expected}, text: {text}");
        assert_eq!(text.contains("fatal: detected dubious ownership in repository"), is_unreadable, "Git's message is told: {text}");
        let (label, command, is_implemented) = shown_link.expect("there is something to do");
        let (expected_label, expected_command) = link.expect("there is something to do");
        assert_eq!((&*label, is_implemented), (expected_label, Some(json!(!is_creating))), "case: {expected}");
        assert!(is_creating || command == expected_command, "case: {expected}, command: {command}");
        assert_eq!(drawn, [true, true, false, false, false], "case: {expected}");
        assert_eq!(sections, [""; 0], "case: {expected}");
    }
}

/// Covers GITCHANGES-010 and GITBASE-014: the link reads the repository again, and the window shows it.
#[test]
fn link_when_clicked_should_try_to_read_the_repository_again() {
    // Arrange
    let mut changes = ChangesWindow::new(GitShell::new().expect("the service is created")).expect("the window opens");
    changes.git.shell.open_solution(&work_folder());
    changes.git.shell.answer_next(RepositoryReading::GitNotFound).expect("the repository is read");

    // Act
    changes.click(LINK);
    let answered = changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(sample()))));

    // Assert
    assert_eq!(answered, Ok(()));
    assert_eq!((changes.is_drawn(TEXT), changes.is_drawn(MESSAGE_BOX)), (false, true));
    assert_eq!(changes.field("/text"), Some(Value::Null));
}

/// Covers GITCHANGES-020: the branch, or the short id of the commit without one. The picker works since stage 3, so the box is not marked.
#[test]
fn branch_box_when_the_repository_was_read_should_name_what_is_checked_out() {
    // Arrange
    let commit = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
    let long = "feature/a-name-that-has-no-room-in-the-box-of-a-window-with-the-usual-width-and-is-therefore-shortened";

    for (branch, expected) in [(Some("main"), "main"), (Some(long), long), (None, "1a2b3c4d (detached)")] {
        let snapshot = snapshot_of(RepositorySnapshotOverrides {
            branch: Override::Fixed(branch.map(str::to_owned)),
            commit: Override::Fixed(Some(commit.to_owned())),
            ..RepositorySnapshotOverrides::default()
        });

        // Act
        let changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

        // Assert
        assert_eq!((changes.text("/branchBox/text"), changes.field("/branchBox/isImplemented")), (expected.to_owned(), Some(json!(true))));
        if branch.is_some() {
            assert_eq!(changes.text("/branchBox/tooltip"), expected);
        }
    }
}

/// Covers GITCHANGES-022 and GITCHANGES-023: the numbers are the whole ones, and without a server only the link is there.
#[test]
fn commits_line_when_the_branch_and_the_server_differ_should_have_both_numbers() {
    // Arrange
    let cases = [
        (Some((120, 0)), json!("120 / 0"), json!("120 outgoing / 0 incoming commits")),
        (Some((0, 1_234)), json!("0 / 1234"), json!("0 outgoing / 1234 incoming commits")),
        (None, Value::Null, Value::Null),
    ];

    for (counts, text, tooltip) in cases {
        let commit_counts = Override::Fixed(counts.map(|(outgoing, incoming)| CommitCounts { outgoing, incoming }));

        // Act
        let changes = ChangesWindow::with_snapshot(&snapshot_of(RepositorySnapshotOverrides { commit_counts, ..RepositorySnapshotOverrides::default() }))
            .expect("the window opens");

        // Assert
        let line = ["text", "tooltip", "link/label", "link/command", "link/isImplemented"].map(|field| changes.field(&format!("/commitsLine/{field}")));
        let expected = [text, tooltip, json!("View all commits"), json!("view.git-repository"), json!(false)];
        assert_eq!(line, expected.map(Some), "case: {counts:?}");
    }
}

/// Covers GITCONFLICT-001, GITCONFLICT-002 and GITCHANGES-022: what is in progress takes the place of the numbers and of the link, with a warning while files
/// are in conflict.
#[test]
fn commits_line_when_an_operation_is_in_progress_should_say_so() {
    // Arrange
    let second_of_five = Some(OperationStep { number: 2, count: 5 });
    let cases = [
        (OngoingOperationKind::Merge, None, "Merge in progress"),
        (OngoingOperationKind::Rebase, second_of_five, "Rebase in progress (2 of 5)"),
        (OngoingOperationKind::CherryPick, None, "Cherry-pick in progress"),
        (OngoingOperationKind::Revert, None, "Revert in progress"),
    ];

    for (kind, step, expected) in cases {
        for (files, suffix) in [(vec![in_conflict("clash.txt")], " with conflicts"), (vec![staged("clash.txt")], "")] {
            let operation = OngoingOperation { kind, step, current: "main".to_owned(), incoming: "topic".to_owned() };
            let snapshot = snapshot_of(RepositorySnapshotOverrides {
                ongoing_operation: Override::Fixed(Some(operation)),
                files: Override::Fixed(files),
                ..RepositorySnapshotOverrides::default()
            });

            // Act
            let changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

            // Assert
            assert_eq!(changes.text("/commitsLine/text"), format!("{expected}{suffix}"));
            assert_eq!(changes.field("/commitsLine/hasWarning"), Some(json!(!suffix.is_empty())), "case: {expected}{suffix}");
            assert_eq!(changes.field("/commitsLine/link"), Some(Value::Null), "case: {expected}{suffix}");
        }
    }
}

/// Covers GITREMOTE-001, GITREMOTE-003, GITREMOTE-020, GITCHANGES-007 and GITBASE-070: the buttons for the server are there since stage 4, and the rows
/// of their menu that belong to later stages are marked.
#[test]
fn toolbar_when_the_window_opens_should_have_the_buttons_of_the_server() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    let names = ["Fetch", "Pull", "Push", "Sync (Pull then Push)", "Additional operations"];
    let rows = [
        "Fetch from",
        "Pull from",
        "Push to",
        "Sync (Pull then Push) with",
        "Push All Tags (--tags) to",
        "Manage Remotes...",
        "-",
        "New Branch...",
        "Manage Branches",
        "-",
        "Open in Browser",
        if cfg!(windows) { "Open in File Explorer" } else { "Open in File Manager" },
        if cfg!(windows) { "Open in Command Prompt" } else { "Open in Terminal" },
        "-",
        "Show Toolbar Actions",
    ];
    let marked = |name: &str| if name == "-" { name.to_owned() } else { format!("{name} (not implemented)") };

    // Act
    let toolbar = entries(changes.field("/toolbar").as_ref());
    let menu = entries(changes.field("/toolbar/4/dropDown/rows").as_ref());
    changes.click("git-additional-operations-button");

    // Assert
    let expected_toolbar = names.map(str::to_owned).to_vec();
    let expected_menu = rows.iter().map(|name| if *name == "Manage Branches" { marked(name) } else { (*name).to_owned() }).collect::<Vec<_>>();
    assert_eq!(toolbar, expected_toolbar);
    assert_eq!(menu, expected_menu);
    assert!(changes.is_drawn("menu-0"), "the menu opens, so that its red rows can be seen");
}

/// Covers GITCHANGES-034, GITCHANGES-035, GITCHANGES-036, GITCHANGES-070 and GITCONFLICT-001: what the button says and when it is enabled. An empty message
/// does not disable it.
#[test]
fn commit_button_when_files_changed_should_say_what_it_commits() {
    // Arrange
    let only_new = || vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)];
    let cases = [
        (Vec::new(), "Commit All", false),
        (sample(), "Commit All", true),
        (only_new(), "Commit All", true),
        (vec![staged("one.txt"), modified("two.txt")], "Commit Staged", true),
        (vec![in_conflict("clash.txt"), modified("two.txt")], "Commit All", false),
        (vec![in_conflict("clash.txt"), staged("two.txt")], "Commit Staged", false),
    ];
    let button = |changes: &ChangesWindow| (changes.text("/commitButton/label"), changes.field("/commitButton/isEnabled"));

    for (files, label, is_enabled) in cases {
        // Act
        let changes = ChangesWindow::with_files(files.clone()).expect("the window opens");

        // Assert
        assert_eq!(button(&changes), (label.to_owned(), Some(json!(is_enabled))), "case: {files:?}");
        assert_eq!(changes.field("/amend/isImplemented"), Some(json!(true)), "amending works since stage 2");
    }
    let changes = ChangesWindow::with_files(only_new()).expect("the window opens");
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &COMMIT_ALL_INCLUDES_NEW_FILES, false));
    changes.git.shell.context.run_until_parked();
    assert_eq!(button(&changes), ("Commit All".to_owned(), Some(json!(false))), "new files are left out");
    assert!(changes.text("/commitButton/tooltip").contains("staged"), "the tooltip says what to do: {}", changes.text("/commitButton/tooltip"));
}

/// Covers GITCHANGES-039: the button's menu, whose rows follow what is staged.
#[test]
fn commit_menu_when_something_is_staged_or_not_should_name_it() {
    for (files, what) in [(sample(), "All"), (vec![staged("one.txt")], "Staged")] {
        // Arrange
        let mut changes = ChangesWindow::with_files(files).expect("the window opens");
        let expected = [
            format!("Commit {what}"),
            format!("Commit {what} and Push"),
            format!("Commit {what} and Sync"),
            "-".to_owned(),
            "Stash All (--include-untracked)".to_owned(),
            "Stash All and Keep Staged (--keep-index)".to_owned(),
        ];
        changes.run("git.set-commit-message", &[("text", "Fix")]);

        // Act
        let rows = entries(changes.field("/commitButton/menu").as_ref());
        let shortcut = changes.text("/commitButton/menu/0/shortcut");
        changes.click(COMMIT_MENU_BUTTON);
        let (menu, button) = (changes.bounds("menu-0"), changes.bounds(COMMIT_BUTTON));
        changes.click("menu-0-row-0");

        // Assert
        assert_eq!((rows, &*shortcut), (expected.to_vec(), "Ctrl+Enter"));
        assert!((menu.top() - button.bottom()).abs() <= px(1.0), "it hangs from the button: {menu:?}, {button:?}");
        assert!(menu.left() <= button.left() + px(1.0) && menu.right() > button.right(), "it starts at the button where there is room: {menu:?}, {button:?}");
        assert!(started_commit(&changes).is_some(), "the first row commits");
    }
}

/// Covers GITCHANGES-034, GITCHANGES-035 and GITCHANGES-037: the button and Ctrl+Enter, from anywhere in the window, do what the button says, and only once
/// while the commit runs.
#[test]
fn commit_when_the_button_or_its_shortcut_is_pressed_should_commit_what_the_button_says() {
    let press_button = |changes: &mut ChangesWindow| changes.click(COMMIT_BUTTON);
    let press_in_message = |changes: &mut ChangesWindow| {
        changes.show();
        changes.press("ctrl-enter");
    };
    let press_in_tree = |changes: &mut ChangesWindow| {
        changes.click_row("changes", 1);
        changes.press("ctrl-enter");
    };
    let ways: [fn(&mut ChangesWindow); 3] = [press_button, press_in_message, press_in_tree];

    for (index, way) in ways.into_iter().enumerate() {
        for (files, scope) in [(sample(), CommitScope::AllChanges), (vec![staged("one.txt"), modified("two.txt")], CommitScope::Staged)] {
            // Arrange
            let mut changes = ChangesWindow::with_files(files).expect("the window opens");
            changes.run("git.set-commit-message", &[("text", "Add a total")]);

            // Act
            way(&mut changes);
            let commit = changes.git.shell.next_operation().expect("a commit was started");
            let while_running = changes.field("/commitButton/isEnabled");
            way(&mut changes);
            let is_started_twice = changes.git.shell.next_operation().is_some();

            // Assert
            let expected = GitOperation::Commit { message: "Add a total".to_owned(), scope };
            assert_eq!(commit.operation(), &expected, "case: {index}");
            assert_eq!((while_running, is_started_twice), (Some(json!(false)), false), "case: {index}");
            assert_eq!(changes.message(), "Add a total", "nothing was typed, case: {index}");
        }
    }
}

/// Covers GITCHANGES-035: without a message nothing is committed, and the next thing the user types is the message.
#[test]
fn commit_button_when_the_message_is_empty_should_put_the_focus_into_the_message_box() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.click_row("changes", 1);

    // Act
    changes.click(COMMIT_BUTTON);
    let (operation, bar) = (changes.git.shell.next_operation().is_some(), changes.bar_text());
    changes.type_text("Fix");

    // Assert
    assert_eq!((operation, &*bar), (false, "Type a message for the commit first."));
    assert_eq!(changes.message(), "Fix");
}

/// Covers GITCHANGES-037, GITCHANGES-038 and GITCHANGES-060: a successful commit empties the box and the sections, and a failed one leaves the message.
#[test]
fn commit_when_it_ends_should_empty_the_box_or_keep_the_message() {
    // Arrange
    let failed = OperationOutcome::Failed { reason: rustide_git::FailureReason::Other, message: GitMessage::from_output(b"the hook says no") };
    let done = OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) };

    for (outcome, files_after, message_after) in [(failed, sample(), "Fix"), (done, Vec::new(), "")] {
        let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
        changes.show();
        changes.type_text("Fix");
        changes.click(COMMIT_BUTTON);

        // Act
        changes.git.shell.end_next_operation(outcome, &snapshot_with(files_after.clone())).expect("the commit ran");
        let message = changes.message();
        changes.show();
        changes.type_text("!");

        // Assert
        assert_eq!(message, message_after);
        assert_eq!(changes.message().len(), message_after.len() + 1, "the box shows the same: {}", changes.message());
        assert_eq!(changes.field("/commitButton/isEnabled"), Some(json!(!files_after.is_empty())));
    }
}

/// Covers GITCHANGES-030 and GITCHANGES-032: Enter starts a new line, and the caret moves between the lines. Tab does not go into the text.
#[test]
fn message_box_when_keys_are_pressed_should_edit_several_lines() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();

    // Act
    changes.type_text("Add a total");
    changes.press("enter enter");
    changes.type_text("# Why");
    let typed = changes.message();
    changes.press("up up end");
    changes.type_text("!");
    let in_first_line = changes.message();
    changes.press("down down home");
    changes.type_text(">");
    let in_last_line = changes.message();
    changes.press("shift-up backspace");
    let joined = changes.message();
    changes.press("tab");
    changes.type_text("x");

    // Assert
    assert_eq!(typed, "Add a total\n\n# Why");
    assert_eq!(in_first_line, "Add a total!\n\n# Why");
    assert_eq!(in_last_line, "Add a total!\n\n># Why");
    assert!(joined.len() < in_last_line.len() && joined.starts_with("Add a total!"), "a selection over two lines is deleted: {joined}");
    assert!(!changes.message().contains(['\t', 'x']), "Tab goes on to the next part of the window: {}", changes.message());
    assert!(changes.git.shell.next_operation().is_none(), "Enter does not commit");
}

/// Covers GITCHANGES-030: a long line wraps, so that Up goes to the row above in the same line, and a scroll bar is there when the text needs one.
#[test]
fn message_box_when_the_text_has_no_room_should_wrap_and_scroll() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    let long = "word ".repeat(40);
    changes.show();
    let is_bar_drawn_at_first = changes.is_drawn(MESSAGE_SCROLL_BAR);

    // Act
    changes.type_text(&long);
    changes.press("up");
    changes.type_text("X");
    let typed = changes.message();
    changes.press("ctrl-a backspace");
    for _ in 0..30 {
        changes.press("enter");
    }
    let is_bar_drawn_later = changes.is_drawn(MESSAGE_SCROLL_BAR);
    let box_height = changes.bounds(MESSAGE_BOX).size.height;
    changes.press("ctrl-a backspace");

    // Assert
    let place = typed.find('X').expect("it was typed");
    assert!(place > 0 && place < long.len(), "the caret went up within the line, to {place}");
    assert_eq!((is_bar_drawn_at_first, is_bar_drawn_later, changes.is_drawn(MESSAGE_SCROLL_BAR)), (false, true, false));
    assert_eq!(box_height, changes.bounds(MESSAGE_BOX).size.height, "the box does not grow");
}

/// Covers GITCHANGES-030: an empty box says what it is for, until something is typed, with or without the focus.
#[test]
fn message_box_when_it_is_empty_should_show_the_placeholder() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");

    // Act
    changes.run(SHOW, &[]);
    let (text_box, placeholder) = (changes.bounds(MESSAGE_BOX), changes.bounds(MESSAGE_PLACEHOLDER));
    changes.type_text("a");
    let while_typed = changes.is_drawn(MESSAGE_PLACEHOLDER);
    changes.press("backspace");
    let after_deleting = changes.is_drawn(MESSAGE_PLACEHOLDER);
    changes.run("git.set-commit-message", &[("text", "b")]);

    // Assert
    assert!(placeholder.is_contained_within(&text_box), "it is in the box: {placeholder:?}, {text_box:?}");
    assert_eq!((while_typed, after_deleting, changes.is_drawn(MESSAGE_PLACEHOLDER)), (false, true, false));
}

/// Covers GITCHANGES-030: a click puts the caret into the line under the pointer.
#[test]
fn message_box_when_a_line_is_clicked_should_put_the_caret_there() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();
    changes.type_text("first");
    changes.press("enter");
    changes.type_text("second");
    let text_box = changes.bounds(MESSAGE_BOX);

    // Act
    changes.press_at(point(text_box.right() - px(30.0), text_box.top() + px(10.0)), MouseButton::Left, 1);
    changes.type_text("!");

    // Assert
    assert_eq!(changes.message(), "first!\nsecond");
}

/// Covers GITCHANGES-030, MENUBAR-030 and UNDOREDO-010: the commands of the Edit menu act on the message while the user types it, and so do their keys. Line
/// breaks survive the clipboard.
#[test]
fn message_box_when_text_is_cut_pasted_and_undone_should_change_the_message() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();
    changes.type_text("one");
    changes.press("enter");
    changes.type_text("two");
    let target = changes
        .git
        .shell
        .context
        .read(|app| if let Some(EditTarget::TextField(field)) = EditTarget::current(app) { Some(field.read(app).text().to_owned()) } else { None });

    // Act
    changes.press("ctrl-a ctrl-x");
    let after_cutting = changes.message();
    changes.press("ctrl-v ctrl-v");
    let after_pasting = changes.message();
    changes.press("ctrl-z");
    let after_undoing = changes.message();
    changes.press("ctrl-y");

    // Assert
    assert_eq!(target.as_deref(), Some("one\ntwo"), "the Edit menu acts on the message box");
    assert_eq!(after_cutting, "");
    assert_eq!(after_pasting, "one\ntwoone\ntwo");
    assert_eq!(after_undoing, "one\ntwo");
    assert_eq!(changes.message(), after_pasting);
}

/// Covers GITCHANGES-030, GITCHANGES-031 and GITBASE-015: a state that arrives while the user types changes neither the text nor the caret, and the window may
/// be closed and shown again in between.
#[test]
fn message_box_when_the_window_is_busy_or_closed_should_lose_nothing() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();
    changes.type_text("ac");
    changes.press("left");

    // Act
    changes.read_again(vec![modified("other.txt")]).expect("the repository is read");
    changes.type_text("b");
    let while_reading = changes.message();
    changes.run("window.close-tool-window", &[("toolWindow", WINDOW.as_str())]);
    changes.read_again(sample()).expect("the repository is read");
    let while_closed = changes.message();
    changes.show();
    changes.press("ctrl-end");
    changes.type_text("d");

    // Assert
    assert_eq!((&*while_reading, &*while_closed), ("abc", "abc"));
    assert_eq!(changes.message(), "abcd");
}

/// Covers GITCHANGES-031, GITCHANGES-090 and GITBASE-080: what a command writes is in the box, also when the window is closed, and can be edited there. Each
/// repository has its own text.
#[test]
fn message_box_when_the_message_is_set_from_elsewhere_should_show_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.run("window.close-tool-window", &[("toolWindow", WINDOW.as_str())]);
    let other = work_folder().join("inner");
    let snapshot_of_other = snapshot_of(RepositorySnapshotOverrides { top_folder: Override::Fixed(other.clone()), ..RepositorySnapshotOverrides::default() });

    // Act
    changes.run("git.set-commit-message", &[("text", "one\ntwo")]);
    changes.show();
    changes.press("ctrl-end");
    changes.type_text("!");
    let edited = changes.message();
    changes.git.shell.close_solution();
    changes.git.shell.open_solution(&other);
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_of_other))).expect("the repository is read");
    changes.show();
    changes.type_text("other");
    let of_other = changes.message();
    changes.git.shell.close_solution();
    changes.git.shell.open_solution(&work_folder());
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(sample())))).expect("the repository is read");
    changes.show();
    changes.press("ctrl-end");
    changes.type_text("?");

    // Assert
    assert_eq!((&*edited, &*of_other), ("one\ntwo!", "other"));
    assert_eq!(changes.message(), "one\ntwo!?");
}

/// Covers GITCHANGES-034 and GITBASE-080: without a main window, as when only agents use Rustide, the commands and the state work just the same.
#[test]
fn state_when_there_is_no_main_window_should_be_complete() {
    // Arrange
    let mut shell = GitShell::with_snapshot(&snapshot_with(sample())).expect("the repository is read");
    let service = shell.service.clone().expect("the service is there");
    let docking = shell.context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        let docking = app.new(|_| DockingService::new(0.25));
        register_git_changes_window(app, &service, &docking).map(|()| docking)
    });
    let path = work_path("one.txt");

    // Act
    let outcomes = [
        shell.run("git.select-change", &[("section", "changes"), ("path", &path.to_string_lossy())]),
        shell.run("git.set-commit-message", &[("text", "Fix")]),
        shell.run("git.toggle-changes-section", &[("section", "changes")]),
        shell.run("git.toggle-changes-section", &[("section", "changes")]),
    ];

    // Assert
    let state = shell.context.read(|app| StateRegistry::read(app, "git.changes")).unwrap_or_default();
    let selected: Vec<&Value> =
        state.get("rows").and_then(Value::as_array).into_iter().flatten().filter(|row| row.get("isSelected") == Some(&json!(true))).collect();
    assert!(docking.is_ok(), "the window is registered");
    assert_eq!(outcomes, [const { CommandOutcome::Completed }; 4]);
    assert_eq!(selected.iter().map(|row| row.get("name")).collect::<Vec<_>>(), [Some(&json!("one.txt"))], "{state}");
    assert_eq!((state.get("message"), state.pointer("/commitButton/isEnabled")), (Some(&json!("Fix")), Some(&json!(true))));
    assert_eq!((state.get("view"), state.get("filter")), (Some(&json!("tree")), Some(&Value::Null)));
}

/// Covers GITCHANGES-036: when only new files are left out, the disabled Commit button has a tooltip that says they have to be staged first.
#[test]
fn commit_button_when_only_new_files_are_left_out_should_show_a_tooltip_that_says_what_to_do() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![changed("new.txt", ChangeSection::Changes, ChangeKind::Added)]).expect("the window opens");
    changes.git.shell.context.update(|app| SettingsRegistry::set(app, &COMMIT_ALL_INCLUDES_NEW_FILES, false));
    changes.git.shell.context.run_until_parked();
    changes.show();

    // Act
    changes.git.point_at(COMMIT_BUTTON);
    changes.git.shell.pass(Duration::from_secs(2));

    // Assert
    assert!(changes.is_drawn("tooltip"), "the disabled Commit button says what to do");
    let (tooltip, button) = (changes.bounds("tooltip"), changes.bounds(COMMIT_BUTTON));
    assert!(tooltip.top() >= button.bottom(), "the tooltip opens below the button: {tooltip:?}, {button:?}");
}

/// Covers GITCONFLICT-025 and GITCHANGES-034: while a merge waits for its commit, the button offers Commit Staged and commits what is staged, also when
/// nothing is staged.
#[test]
fn commit_button_when_a_merge_waits_for_its_commit_should_offer_commit_staged() {
    // Arrange
    let merge = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "main".to_owned(), incoming: "topic".to_owned() };
    let merge_with = |files: Vec<rustide_git::ChangedFile>| {
        snapshot_of(RepositorySnapshotOverrides {
            ongoing_operation: Override::Fixed(Some(merge.clone())),
            files: Override::Fixed(files),
            ..RepositorySnapshotOverrides::default()
        })
    };
    let cases = [("nothing staged", Vec::new()), ("changes left out", vec![modified("a.txt")])];

    for (case, files) in cases {
        let mut changes = ChangesWindow::with_snapshot(&merge_with(files)).expect("the window opens");
        changes.run("git.set-commit-message", &[("text", "Merge branch 'topic'")]);

        // Act
        let label = (changes.text("/commitButton/label"), changes.text("/commitButton/menu/0/label"), changes.field("/commitButton/isEnabled"));
        changes.click(COMMIT_BUTTON);
        let started = changes.git.shell.next_operation().map(|operation| operation.operation().clone());

        // Assert
        assert_eq!(label, ("Commit Staged".to_owned(), "Commit Staged".to_owned(), Some(json!(true))), "case: {case}");
        assert_eq!(started, Some(GitOperation::Commit { message: "Merge branch 'topic'".to_owned(), scope: CommitScope::Staged }), "case: {case}");
    }
}

/// Covers GITCHANGES-039: every row of the Commit button's menu has the icon of its spec, the commit ring for the rows that commit.
#[test]
fn commit_menu_when_its_commands_are_registered_should_have_the_icon_of_each_row() {
    // Arrange
    let changes = ChangesWindow::with_files(sample()).expect("the window opens");
    let shell = &changes.git.shell;
    let expected = [
        ("git.commit-all", Some("commit")),
        ("git.commit-staged", Some("commit")),
        ("git.commit-and-push", Some("commit")),
        ("git.commit-and-sync", Some("commit")),
        ("git.stash-all", Some("stash")),
        ("git.stash-all-keep-staged", Some("stash")),
    ];

    // Act
    let icons = expected.map(|(id, _)| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)).and_then(|command| command.icon)));

    // Assert
    assert_eq!(icons, expected.map(|(_, icon)| icon), "the menu rows of the Commit button");
}

/// Covers GITCONFLICT-003 and GITCONFLICT-001: during a rebase the Commit button becomes Continue, and Skip and Abort stand beside it.
#[test]
fn commit_button_when_a_rebase_is_in_progress_should_offer_continue_skip_and_abort() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![staged("b.txt")]),
        ..RepositorySnapshotOverrides::default()
    });

    // Act
    let changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Assert
    assert_eq!(changes.text("/commitButton/label"), "Continue", "Continue replaces Commit during a rebase");
    assert_eq!(changes.field("/commitButton/isEnabled"), Some(json!(true)), "it can continue when no file is in conflict");
    let buttons = changes.field("/operationButtons").and_then(|buttons| buttons.as_array().cloned()).unwrap_or_default();
    let commands: Vec<String> = buttons.iter().filter_map(|button| button.get("command").and_then(|command| command.as_str()).map(str::to_owned)).collect();
    assert_eq!(commands, ["git.continue-operation", "git.skip-commit", "git.abort-operation"]);
    let short = snapshot.commit.as_deref().map_or_else(String::new, |commit| commit.chars().take(8).collect());
    assert_eq!(changes.text("/branchBox/text"), format!("Detached at {short}"), "the branch box names the commit");
    assert_eq!(changes.text("/messagePlaceholder"), "Enter a message", "the message box asks for a message without <Required>");
    assert_eq!(changes.bar_text(), "", "no notice about a terminal stands in the bar");
}

/// Covers GITCONFLICT-004: while a merge or the like is in progress, fetching, pulling, pushing and syncing are disabled, and so are creating a branch and
/// stashing.
#[test]
fn toolbar_when_an_operation_is_in_progress_should_disable_the_commands_that_change_the_repository() {
    // Arrange
    let cases = [
        (OngoingOperationKind::Merge, "merge"),
        (OngoingOperationKind::Rebase, "rebase"),
        (OngoingOperationKind::CherryPick, "cherry-pick"),
        (OngoingOperationKind::Revert, "revert"),
    ];

    for (kind, case) in cases {
        let operation = OngoingOperation { kind, step: None, current: "topic".to_owned(), incoming: "main".to_owned() };
        let snapshot = snapshot_of(RepositorySnapshotOverrides {
            ongoing_operation: Override::Fixed(Some(operation)),
            files: Override::Fixed(vec![staged("b.txt")]),
            ..RepositorySnapshotOverrides::default()
        });
        let changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

        // Act
        let toolbar = (0..4).map(|index| changes.field(&format!("/toolbar/{index}/isEnabled"))).collect::<Vec<_>>();
        let stash = (4..=5).map(|index| changes.field(&format!("/commitButton/menu/{index}/isEnabled"))).collect::<Vec<_>>();
        let commands = ["git.new-branch", "git.stash-all", "git.stash-all-keep-staged"].map(|id| changes.git.shell.is_enabled(id));

        // Assert
        assert!(toolbar.iter().all(|is_enabled| is_enabled == &Some(json!(false))), "case: {case}: {toolbar:?}");
        assert!(stash.iter().all(|is_enabled| is_enabled == &Some(json!(false))), "case: {case}: {stash:?}");
        assert_eq!(commands, [false; 3], "case: {case}");
    }
}

/// Covers GITMENU-001 and GITCHANGES-002: Git > Commit or Stash... shows the Git Changes window and puts the focus into its message box.
#[test]
fn commit_or_stash_when_run_should_show_the_window_and_put_the_focus_into_the_message_box() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.run("window.close-tool-window", &[("toolWindow", WINDOW.as_str())]);
    let was_open = changes.git.is_open(WINDOW);

    // Act
    let outcome = changes.run("git.commit-or-stash", &[]);
    changes.type_text("Fix");

    // Assert
    assert_eq!((was_open, outcome, changes.git.is_open(WINDOW)), (false, CommandOutcome::Completed, true));
    assert_eq!(changes.message(), "Fix");
}

/// Covers GITREMOTE-001: while an operation is in progress, the four buttons beside the branch box show their disabled glyphs.
#[test]
fn toolbar_when_an_operation_is_in_progress_should_show_the_disabled_glyphs() {
    // Arrange
    let merge = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "topic".to_owned(), incoming: "main".to_owned() };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(merge)),
        files: Override::Fixed(vec![staged("b.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");

    // Act
    let disabled = ["icon-fetch-disabled", "icon-pull-disabled", "icon-push-disabled", "icon-sync-disabled"].map(|glyph| changes.git.bounds(glyph).is_some());
    let enabled = changes.git.bounds("icon-fetch").is_some();

    // Assert
    assert_eq!((disabled, enabled), ([true; 4], false), "the buttons show the dark gray glyphs while their commands are disabled");
}

/// Covers GITREMOTE-001 and GITREMOTE-020: the "..." beside the branch box is one button that opens its menu, without a drop-down part, and runs
/// no command itself.
#[test]
fn additional_operations_when_clicked_should_open_its_menu_without_a_drop_down_part() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");

    // Act
    let has_drop_down_part = changes.git.bounds("git.additional-operations-drop-down").is_some();
    changes.click("git-additional-operations-button");

    // Assert
    assert_eq!((has_drop_down_part, changes.is_drawn("menu-0")), (false, true), "one button, whose menu is open");
}

/// Covers the disabled field among the edge cases of specs/shell/text-field.md and GITCHANGES-002: while the message box is disabled, showing the
/// window does not give it the focus and Tab leaves it out.
#[test]
fn message_box_when_it_is_disabled_should_not_take_the_focus_and_be_left_out_by_tab() {
    // Arrange
    let mut changes = ChangesWindow::new(GitShell::new().expect("the service is created")).expect("the window opens");
    changes.git.shell.open_solution(&work_folder());
    changes.show();

    // Act
    let after_show = changes.git.shell.context.read(|app| matches!(EditTarget::current(app), Some(EditTarget::TextField(_))));
    changes.type_text("x");
    changes.press("tab");
    let after_tab = changes.git.shell.context.read(|app| matches!(EditTarget::current(app), Some(EditTarget::TextField(_))));

    // Assert
    assert_eq!((after_show, after_tab, changes.message()), (false, false, String::new()), "the disabled field takes neither the focus nor the keys");
}

/// Covers GITCHANGES-007 and GITCHANGES-036: only the Commit button that is disabled because new files are left out has a tooltip, as the Commit button has
/// none otherwise.
#[test]
fn commit_button_when_disabled_for_another_reason_should_have_no_tooltip() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let rebasing = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![staged("b.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let have = |changes: &mut ChangesWindow| {
        changes.show();
        changes.git.point_at(COMMIT_BUTTON);
        changes.git.shell.pass(Duration::from_secs(2));
        changes.is_drawn("tooltip")
    };
    let mut nothing_changed = ChangesWindow::with_files(Vec::new()).expect("the window opens");
    let mut conflicting = ChangesWindow::with_files(vec![in_conflict("clash.txt")]).expect("the window opens");
    let mut while_rebasing = ChangesWindow::with_snapshot(&rebasing).expect("the window opens");

    // Act
    let tooltips = [have(&mut nothing_changed), have(&mut conflicting), have(&mut while_rebasing)];

    // Assert
    assert_eq!(tooltips, [false; 3], "no tooltip on the Commit button");
}

/// Covers GITCONFLICT-003 and GITBASE-034: while a rebase is in progress, no notice about a terminal stands in the message bar, also after another
/// operation ran and ended, and the buttons for the rebase stay.
#[test]
fn message_bar_when_staging_during_a_rebase_should_not_name_a_terminal() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let before = changes.bar_text();

    // Act
    changes.run("git.stage-all", &[]);
    changes.git.shell.end_next_operation(DONE, &snapshot).expect("staging ran");
    let after = changes.bar_text();
    let label = changes.text("/commitButton/label");

    // Assert
    assert_eq!(before, "", "the bar does not ask for a terminal before: {before:?}");
    assert_eq!(after, "", "the bar does not ask for a terminal after staging: {after:?}");
    assert_eq!(label, "Continue", "Continue stays offered while the rebase goes on");
}

/// Covers GITREMOTE-003, NOTDONE-002 and NOTDONE-005: the "..." button beside the branch box is marked as not implemented exactly while no row of its menu
/// works; the rows that open the folder or a terminal work since stage 2, so the button is no longer red.
#[test]
fn additional_operations_when_a_row_of_its_menu_is_implemented_should_no_longer_be_marked() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();
    let wash = Theme::dark().colors.not_implemented_icon_wash;
    let button = changes.bounds("git-additional-operations-button");
    let is_marked = |shown: &mut ChangesWindow| shown.git.boxes_painted(wash).iter().any(|mark| mark.intersects(&button));
    let rows = changes.field("/toolbar/4/dropDown/rows").and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
    let works = |id: &str| rows.iter().any(|row| row.get("command") == Some(&json!(id)) && row.get("isImplemented") == Some(&json!(true)));

    // Act
    let state = (changes.field("/toolbar/4/isImplemented"), is_marked(&mut changes));

    // Assert
    assert!(works("git.open-in-file-manager") && works("git.open-in-terminal"), "rows of the menu work: {rows:?}");
    assert_eq!(state, (Some(json!(true)), false), "a row works, so the button is not red");
}

/// Covers GITCONFLICT-003: no notice about a terminal comes back for a rebase, also after the message bar was closed or another state was read.
#[test]
fn message_bar_when_a_rebase_runs_should_not_notice_a_terminal() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let rebasing = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&rebasing).expect("the window opens");
    let shown = changes.bar_text();
    changes.run("git.close-message", &[]);

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(rebasing.clone()))).expect("the repository is read");
    let after_closing = changes.bar_text();
    changes.read_again(vec![modified("a.txt")]).expect("the repository is read");
    let after_ending = changes.bar_text();
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(rebasing))).expect("the repository is read");
    let after_starting_again = changes.bar_text();

    // Assert
    assert_eq!(shown, "", "the bar does not ask for a terminal at first: {shown:?}");
    assert_eq!(after_closing, "", "the bar stays empty while the rebase goes on");
    assert_eq!(after_ending, "", "it is empty when the rebase is over");
    assert_eq!(after_starting_again, "", "a later rebase does not ask for a terminal either: {after_starting_again:?}");
}

/// Covers GITCONFLICT-003 and GITBASE-015: what is in progress belongs to the repository of the solution, so another solution shows its own state.
#[test]
fn branch_box_when_another_solution_is_opened_should_show_its_own_rebase() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let rebasing = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase.clone())),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let other_folder = work_folder().join("Other");
    let plain = snapshot_of(RepositorySnapshotOverrides {
        top_folder: Override::Fixed(other_folder.clone()),
        files: Override::Fixed(vec![modified("b.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let other_rebasing = RepositorySnapshot { ongoing_operation: Some(rebase), ..plain.clone() };
    let mut changes = ChangesWindow::with_snapshot(&rebasing).expect("the window opens");
    let first = changes.text("/branchBox/text");

    // Act
    changes.git.shell.close_solution();
    changes.git.shell.open_solution(&other_folder);
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(plain))).expect("the other repository is read");
    let without_rebase = changes.text("/branchBox/text");
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(other_rebasing))).expect("the repository is read");

    // Assert
    assert!(first.starts_with("Detached at"), "the first repository names its rebase commit: {first:?}");
    assert_eq!(without_rebase, "main", "the other repository shows its branch");
    assert!(changes.text("/branchBox/text").starts_with("Detached at"), "then its own rebase commit is named: {:?}", changes.text("/branchBox/text"));
}

/// Covers GITCONFLICT-003: the bar stays empty when one rebase is followed by another without a read in between.
#[test]
fn message_bar_when_another_rebase_begins_without_a_read_in_between_should_stay_empty() {
    // Arrange
    let first = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let second = OngoingOperation { current: "other".to_owned(), ..first.clone() };
    let first_snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(first)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let second_snapshot = RepositorySnapshot { ongoing_operation: Some(second), ..first_snapshot.clone() };
    let mut changes = ChangesWindow::with_snapshot(&first_snapshot).expect("the window opens");
    let shown = changes.bar_text();
    changes.run("git.close-message", &[]);
    let closed = changes.bar_text();

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(second_snapshot))).expect("the repository is read");
    let after = changes.bar_text();

    // Assert
    assert_eq!(shown, "", "the first rebase puts no notice in the bar: {shown:?}");
    assert_eq!(closed, "", "the bar was closed");
    assert_eq!(after, "", "the next rebase puts no notice in the bar either: {after:?}");
}

/// Covers GITCONFLICT-003 and GITBASE-034: a failure while a rebase is in progress stays until it is closed, and the bar is empty afterwards.
#[test]
fn message_bar_when_staging_fails_during_a_rebase_should_keep_the_failure_until_it_is_closed() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let failure = OperationOutcome::Failed { reason: rustide_git::FailureReason::Other, message: GitMessage::from_output(b"fatal: index locked") };

    // Act
    changes.run("git.stage-all", &[]);
    changes.git.shell.end_next_operation(failure, &snapshot).expect("staging ran");
    let failed = changes.bar_text();
    changes.run("git.close-message", &[]);
    let after_closing = changes.bar_text();

    // Assert
    assert!(failed.contains("index locked"), "the failure stays while the rebase goes on: {failed:?}");
    assert_eq!(after_closing, "", "the bar is empty once the failure is closed: {after_closing:?}");
}

/// Covers GITCONFLICT-003 and GITBASE-034: when a rebase begins while an older information message is in the bar, no notice about a terminal replaces it.
#[test]
fn message_bar_when_a_rebase_begins_after_a_commit_succeeded_should_keep_the_commit_message() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let before_commit = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(vec![modified("a.txt")]), ..RepositorySnapshotOverrides::default() });
    let clean = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(Vec::new()), ..RepositorySnapshotOverrides::default() });
    let rebasing = RepositorySnapshot { ongoing_operation: Some(rebase), ..before_commit.clone() };
    let mut changes = ChangesWindow::with_snapshot(&before_commit).expect("the window opens");
    changes.run("git.set-commit-message", &[("text", "Fix")]);
    changes.run("git.commit-all", &[]);
    changes.git.shell.end_next_operation(OperationOutcome::Succeeded { commit: Some("1a2b3c4d".to_owned()) }, &clean).expect("the commit ran");
    let after_commit = changes.bar_text();

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(rebasing))).expect("the repository is read");
    let after_rebase = changes.bar_text();

    // Assert
    assert!(after_commit.contains("1a2b3c4d"), "the commit is named first: {after_commit:?}");
    assert!(!after_rebase.to_lowercase().contains("terminal"), "no notice about a terminal replaces it: {after_rebase:?}");
    assert_eq!(after_rebase, after_commit, "the commit message stays while the rebase begins");
}

/// Covers GITCONFLICT-003: no notice about a terminal appears while a rebase runs or after it ends.
#[test]
fn message_bar_when_a_rebase_ends_should_stay_empty() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let rebasing = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let ended = snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(vec![modified("a.txt")]), ..RepositorySnapshotOverrides::default() });
    let mut changes = ChangesWindow::with_snapshot(&rebasing).expect("the window opens");
    let shown = changes.bar_text();

    // Act
    changes.git.shell.refresh();
    changes.git.shell.answer_next(RepositoryReading::Ready(Box::new(ended))).expect("the repository is read");
    let after_ending = changes.bar_text();

    // Assert
    assert_eq!(shown, "", "nothing is in the bar while the rebase goes on: {shown:?}");
    assert_eq!(after_ending, "", "nothing is in the bar when the rebase is over");
}

/// Covers GITCHANGES-007: the Amend check box has a tooltip that opens below it while the pointer rests on it.
#[test]
fn amend_when_the_pointer_rests_on_it_should_show_its_tooltip_below() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();
    let amend = changes.bounds("git-amend");

    // Act
    changes.git.point_at("git-amend");
    changes.git.shell.pass(Duration::from_secs(2));

    // Assert
    assert!(changes.is_drawn("tooltip"), "the Amend check box has a tooltip");
    let tooltip = changes.bounds("tooltip");
    assert!(tooltip.top() >= amend.bottom(), "the tooltip opens below it: {tooltip:?}, {amend:?}");
}

/// Covers GITCHANGES-007 and GITCHANGES-035: an enabled Commit button with an empty message has no tooltip.
#[test]
fn commit_button_when_it_is_enabled_with_an_empty_message_should_have_no_tooltip() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample()).expect("the window opens");
    changes.show();

    // Act
    changes.git.point_at(COMMIT_BUTTON);
    changes.git.shell.pass(Duration::from_secs(2));

    // Assert
    assert_eq!(changes.field("/commitButton/isEnabled"), Some(json!(true)));
    assert!(!changes.is_drawn("tooltip"), "the Commit button has no tooltip of its own");
}

/// Covers GITCONFLICT-003: once the user closed the notice of a rebase, it stays closed while an operation runs and ends in the same rebase.
#[test]
fn message_bar_when_the_rebase_notice_was_closed_and_an_operation_runs_should_stay_closed() {
    // Arrange
    let rebase = OngoingOperation {
        kind: OngoingOperationKind::Rebase,
        step: Some(OperationStep { number: 1, count: 2 }),
        current: "topic".to_owned(),
        incoming: "main".to_owned(),
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(Some(rebase)),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.run("git.close-message", &[]);

    // Act
    changes.run("git.stage-all", &[]);
    changes.git.shell.end_next_operation(DONE, &snapshot).expect("staging ran");
    let after_staging = changes.bar_text();

    // Assert
    assert_eq!(after_staging, "", "the closed notice does not come back while the rebase goes on");
}
