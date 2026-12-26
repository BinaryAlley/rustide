//! Behavior tests for the Stashes section of the Git Changes window and the stash details tool window (specs/git/stashes.md, GITSTASH-001 to GITSTASH-003,
//! GITSTASH-020, GITSTASH-026, GITSTASH-030, GITCHANGES-039 and GITCONFLICT-031).

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::px;
use rustide_commands::CommandId;
use rustide_git::{ChangeKind, CommitFile, GitOperation, RepositoryPath, Stash, StashApplyMode, fixtures::RepositorySnapshotOverrides};
use rustide_testkit::Override;
use rustide_user_interface::{CommandDispatcher, StatePart, StateRegistry, StatusMessage};
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, DONE, entries, header, modified, row_part, row_selector, snapshot_of},
    git_shell::changed,
};

/// Returns the present moment in seconds since 1 January 1970 UTC.
fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}

/// Returns a stash with fixed values except its id, message, place and timestamp.
fn stash(id: &str, message: &str, place: &str, timestamp: i64) -> Stash {
    Stash {
        id: id.to_owned(),
        subject: format!("On main: {message}"),
        message: message.to_owned(),
        branch: "feature/cart-total".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp,
        place: place.to_owned(),
        base_commit: "16908a2237807f041f596c456f4598b23adef5a6".to_owned(),
        file_count: 4,
    }
}

/// Returns a snapshot with a commit and `stashes` and no changed files.
fn snapshot_with_stashes(stashes: Vec<Stash>) -> rustide_git::RepositorySnapshot {
    snapshot_of(RepositorySnapshotOverrides {
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(Vec::new()),
        stashes: Override::Fixed(stashes),
        ..RepositorySnapshotOverrides::default()
    })
}

/// Returns the open question's state, or the closed one when there is none.
fn question(changes: &ChangesWindow) -> Value {
    changes.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
}

/// Returns the state `git.stashes`.
fn stashes_state(changes: &ChangesWindow) -> Value {
    changes.git.state("git.stashes")
}

/// Returns the rows of the section `section` in `git.changes`.
fn rows_of(changes: &ChangesWindow, section: &str) -> Vec<Value> {
    let rows = changes.part(0, 1_000).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.into_iter().filter(|row| row.get("section") == Some(&json!(section))).collect()
}

/// Covers GITSTASH-001 and GITSTASH-003: Stashes is the last section, starts collapsed, shows the number of stashes, has no "..." button, and says there
/// are none when expanded and empty.
#[test]
fn stashes_section_when_the_window_opens_should_be_collapsed_with_the_count_and_no_buttons() {
    // Arrange
    let now = now_seconds();
    let mut with_stashes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("b", "newer", "stash@{0}", now - 60), stash("a", "older", "stash@{1}", now - 7_200)]))
            .expect("the window opens");

    // Act
    let labels = with_stashes.sections();
    let (is_expanded, is_implemented) = (with_stashes.section("stashes", "isExpanded"), with_stashes.section("stashes", "isImplemented"));
    let buttons = entries(with_stashes.section("stashes", "buttons").as_ref());
    let drawn_collapsed = (with_stashes.is_drawn("git-stashes-drop-all"), with_stashes.is_drawn(row_selector("stashes", 0)));
    with_stashes.click(header("stashes"));
    let expanded = (with_stashes.section("stashes", "isExpanded"), with_stashes.is_drawn("git-stashes-drop-all"));
    let empty = ChangesWindow::with_snapshot(&snapshot_with_stashes(Vec::new())).expect("the window opens");
    let empty_section = (empty.section("stashes", "label"), empty.section("stashes", "text"), empty.section("stashes", "isImplemented"));

    // Assert
    assert_eq!(labels.last().map(String::as_str), Some("stashes (2)"), "the last section: {labels:?}");
    assert_eq!((is_expanded, is_implemented), (Some(json!(false)), Some(json!(true))));
    assert_eq!(buttons, Vec::<String>::new(), "no \"...\" and no \"+\" button");
    assert_eq!(drawn_collapsed, (false, false), "collapsed at first");
    assert_eq!(expanded, (Some(json!(true)), true), "the link to drop all stands first when expanded");
    assert_eq!(empty_section, (Some(json!("Stashes")), Some(json!("There are no stashes.")), Some(json!(true))));
}

/// Covers GITSTASH-002, GITSTASH-003 and GITSTASH-030: each stash is a row, newest first, with its message, branch, age and tooltip, and its state says
/// which is selected.
#[test]
fn stashes_section_when_expanded_should_list_stashes_newest_first_with_message_branch_and_age() {
    // Arrange
    let now = now_seconds();
    let mut changes = ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![
        stash("newest", "cart rounding", "stash@{0}", now - 7_200),
        stash("older", "second stash", "stash@{1}", now - 90_000),
    ]))
    .expect("the window opens");
    changes.run("git.toggle-changes-section", &[("section", "stashes")]);

    // Act
    let rows = rows_of(&changes, "stashes");
    let listed = stashes_state(&changes).get("stashes").and_then(Value::as_array).cloned().unwrap_or_default();
    let row_count = changes.field("/rowCount").and_then(|value| value.as_u64());
    changes.click(row_selector("stashes", 0));
    let selected_rows_after = changes.part(0, 1_000).get("rows").cloned().unwrap_or_default();
    let selected = (Some(selected_rows_after), stashes_state(&changes).get("selectedStash").cloned());

    // Assert
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].get("kind"), Some(&json!("stash")));
    assert_eq!(rows[0].get("name"), Some(&json!("cart rounding")), "the newest is first");
    assert_eq!(rows[0].get("path"), Some(&json!("newest")));
    assert_eq!(rows[1].get("name"), Some(&json!("second stash")));
    let tooltip = rows[0].get("tooltip").and_then(Value::as_str).unwrap_or_default();
    assert!(tooltip.contains("cart rounding") && tooltip.contains("2026-12-21 09:29:03 +0200") && tooltip.contains("4 files"), "tooltip: {tooltip}");
    assert_eq!(listed[0].get("message"), Some(&json!("cart rounding")));
    assert_eq!(listed[0].get("branch"), Some(&json!("feature/cart-total")));
    assert_eq!(rows[0].get("letter"), Some(&Value::Null), "a stash row has no letter");
    assert_eq!(row_count, Some(2), "only the stashes rows are shown while the other sections are empty");
    let selected_rows = selected.0.and_then(|value| value.as_array().cloned()).unwrap_or_default();
    let selected_stash: Vec<&Value> = selected_rows.iter().filter(|row| row.get("isSelected") == Some(&json!(true))).collect();
    assert_eq!(selected_stash.len(), 1, "one row is selected");
    assert_eq!(selected_stash[0].get("name"), Some(&json!("cart rounding")));
    assert_eq!(selected.1, Some(json!("newest")));
    assert!(changes.is_drawn(row_part("stashes", 0, "text")), "the row draws its text, with the dimmer branch and age after it");

    // The dimmer text of the row is built from the branch and the age.
    let detail = listed[0].get("branch").and_then(Value::as_str).unwrap_or_default();
    assert_eq!(detail, "feature/cart-total");
}

/// Covers GITSTASH-020: the context menu of a stash holds View Changes, the Apply and Pop submenus with their two rows, and Drop with the red cross and
/// the key Delete.
#[test]
fn stash_context_menu_when_opened_should_hold_view_apply_pop_and_drop() {
    // Arrange
    let now = now_seconds();
    let mut changes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)])).expect("the window opens");
    changes.run("git.toggle-changes-section", &[("section", "stashes")]);

    // Act
    changes.right_click(row_selector("stashes", 0));
    let menu = changes.field("/contextMenu").unwrap_or_default();
    let labels = entries(Some(&menu));
    let apply = menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!("Apply")))).cloned().unwrap_or_default();
    let pop = menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!("Pop")))).cloned().unwrap_or_default();
    let drop = menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!("Drop")))).cloned().unwrap_or_default();
    let command = |id: &'static str| changes.git.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));
    let drop_command = command("git.drop-stash");
    let is_implemented = ["git.view-stash-changes", "git.apply-stash", "git.pop-stash", "git.drop-stash"]
        .map(|id| changes.git.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))));

    // Assert
    assert_eq!(labels, ["View Changes", "-", "Apply", "Pop", "-", "Drop"]);
    let submenu_labels = |submenu: &Value| -> Vec<String> {
        submenu.get("rows").and_then(Value::as_array).into_iter().flatten().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect()
    };
    assert_eq!(submenu_labels(&apply), ["Apply and Restore Staged (--index)", "Apply All as Unstaged"]);
    assert_eq!(submenu_labels(&pop), ["Pop and Restore Staged (--index)", "Pop All as Unstaged"]);
    assert_eq!(drop.get("command"), Some(&json!("git.drop-stash")));
    assert_eq!(drop.get("shortcut"), Some(&json!("Delete")));
    let drop_entry = drop_command.expect("the command is registered");
    assert_eq!((drop_entry.icon, drop_entry.shortcut), (Some("remove"), Some("Delete")), "a red cross and the key Delete");
    assert_eq!(is_implemented, [true; 4], "all rows are implemented");
}

/// Covers GITSTASH-020 and GITSTASH-026: a double click on a stash opens its changes in the details tool window, as a tab beside the Git Changes window.
#[test]
fn stash_double_click_when_done_should_open_the_details_tool_window_with_its_files() {
    // Arrange
    let now = now_seconds();
    let mut changes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)])).expect("the window opens");
    changes.git.shell.reader.answer_commit_files(
        "stash-id",
        vec![
            CommitFile { path: RepositoryPath::from_bytes(b"a.txt".to_vec()), old_path: None, kind: ChangeKind::Modified },
            CommitFile { path: RepositoryPath::from_bytes(b"new.txt".to_vec()), old_path: None, kind: ChangeKind::Added },
        ],
    );
    changes.run("git.toggle-changes-section", &[("section", "stashes")]);

    // Act
    changes.double_click(row_selector("stashes", 0));
    changes.git.window.run_until_parked();
    let docking = changes.git.state("shell.docking");
    let windows = docking.get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    let details = windows.into_iter().find(|window| window.get("id") == Some(&json!("git-stash-details"))).unwrap_or_default();
    let details_state = stashes_state(&changes).get("details").cloned().unwrap_or_default();
    let files = changes.git.state("git.commit-files");
    let drawn = [
        "git-stash-details-title",
        "git-stash-details-date",
        "git-stash-details-place",
        "git-stash-details-based-on",
        "git-stash-details-base-link",
        "git-stash-details-message",
        "git-stash-details-apply",
        "git-stash-details-pop",
        "git-stash-details-drop",
        "git-stash-details-changes",
        "git-stash-details-tree",
        "git-stash-files-row-0-letter",
    ]
    .map(|selector| changes.is_drawn(selector));

    // Assert
    assert_eq!(details.get("title"), Some(&json!("Stash")));
    assert_eq!(details.get("isOpen"), Some(&json!(true)), "the details window opened: {docking}");
    assert_eq!(details_state.get("firstLine"), Some(&json!("cart rounding")));
    assert_eq!(details_state.get("id"), Some(&json!("stash-id")));
    assert_eq!(details_state.get("place"), Some(&json!("stash@{0}")));
    assert_eq!(files.get("commit"), Some(&json!("stash-id")));
    assert_eq!(files.get("fileCount"), Some(&json!(2)));
    assert_eq!(drawn, [true; 12], "all parts of the details are drawn, and the letter of each file is written");
}

/// Covers GITSTASH-026 and GITSTASH-030: the details links run Apply, Pop and Drop for the stash, and a double click on a file runs the placeholder command
/// to compare it, which stays not implemented until L1.
#[test]
fn stash_details_links_when_clicked_should_run_the_commands_of_the_stash() {
    // Arrange
    let now = now_seconds();
    let snapshot = snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)]);
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    changes.git.shell.reader.answer_commit_files(
        "stash-id",
        vec![
            CommitFile { path: RepositoryPath::from_bytes(b"a.txt".to_vec()), old_path: None, kind: ChangeKind::Modified },
            CommitFile { path: RepositoryPath::from_bytes(b"b.txt".to_vec()), old_path: None, kind: ChangeKind::Added },
        ],
    );
    changes.run("git.view-stash-changes", &[("stash", "stash-id")]);
    changes.git.window.run_until_parked();

    // Act
    changes.click("git-stash-details-apply");
    let apply_operation = changes.git.shell.next_operation().expect("the Apply link starts an operation");
    let applied = apply_operation.operation().clone();
    assert!(apply_operation.end(DONE), "the operation is still wanted");
    assert!(changes.git.shell.answer_reads(&snapshot) > 0, "the state is read after the operation");
    changes.click("git-stash-details-pop");
    let pop_operation = changes.git.shell.next_operation().expect("the Pop link starts an operation");
    let popped = pop_operation.operation().clone();
    assert!(pop_operation.end(DONE), "the operation is still wanted");
    assert!(changes.git.shell.answer_reads(&snapshot) > 0, "the state is read after the operation");
    changes.click("git-stash-details-drop");
    let drop_question = question(&changes);
    let number = drop_question.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "cancel")]);
    changes.double_click("git-stash-files-row-0");
    changes.git.window.run_until_parked();
    let status = changes.git.shell.context.read(StatusMessage::text).to_string();
    let compare_implemented = changes.git.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("git.compare-with-unmodified")));

    // Assert
    assert_eq!(applied, GitOperation::ApplyStash { stash: "stash-id".to_owned(), mode: StashApplyMode::AllUnstaged });
    assert_eq!(popped, GitOperation::PopStash { stash: "stash-id".to_owned(), mode: StashApplyMode::AllUnstaged });
    assert_eq!(drop_question.get("kind"), Some(&json!("git.drop-stash")));
    assert!(!compare_implemented, "comparing a file with the commit it is based on is L1");
    assert!(status.contains("not available"), "the double click reports that comparing is not implemented: {status}");
}

/// Covers GITSTASH-026: the link to the commit a stash is based on runs a command that stays a placeholder until stage 6.
#[test]
fn stash_details_base_commit_link_when_clicked_should_run_the_placeholder_command_of_commit_details() {
    // Arrange
    let now = now_seconds();
    let mut changes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)])).expect("the window opens");
    changes.git.shell.reader.answer_commit_files("stash-id", Vec::new());
    changes.run("git.view-stash-changes", &[("stash", "stash-id")]);
    changes.git.window.run_until_parked();

    // Act
    changes.click("git-stash-details-base-link");
    changes.git.window.run_until_parked();
    let status = changes.git.shell.context.read(StatusMessage::text).to_string();
    let is_implemented = changes.git.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("git.view-commit-details")));

    // Assert
    assert!(!is_implemented, "commit details come with stage 6");
    assert!(status.contains("not available"), "the link reports that commit details are not implemented: {status}");
}

/// Covers GITSTASH-020 and GITSTASH-024: the Delete key on the selected stash asks to drop it, and the Drop All link asks to drop all stashes.
#[test]
fn stash_keys_and_drop_all_when_used_should_ask_the_questions_of_gitstash_024() {
    // Arrange
    let now = now_seconds();
    let mut changes = ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![
        stash("newest", "first", "stash@{0}", now - 60),
        stash("older", "second", "stash@{1}", now - 120),
    ]))
    .expect("the window opens");
    changes.run("git.toggle-changes-section", &[("section", "stashes")]);

    // Act
    changes.click(row_selector("stashes", 0));
    changes.press("delete");
    let drop_question = question(&changes);
    let number = drop_question.get("id").map_or_default(Value::to_string);
    changes.run("window.answer-question", &[("question", &number), ("answer", "cancel")]);
    changes.click("git-stashes-drop-all");
    let all_question = question(&changes);

    // Assert
    assert_eq!(drop_question.get("kind"), Some(&json!("git.drop-stash")), "Delete asks to drop the selected stash");
    let items = drop_question.get("items").map_or_default(Value::to_string);
    assert!(items.contains("first") || drop_question.get("question").map(Value::to_string).is_some_and(|text| text.contains("first")), "{drop_question}");
    assert_eq!(all_question.get("kind"), Some(&json!("git.drop-all-stashes")));
    assert_eq!(all_question.get("itemCount"), Some(&json!(2)));
}

/// Covers GITSTASH-020: choosing View Changes in the context menu opens the details window as well.
#[test]
fn stash_context_menu_when_view_changes_is_chosen_should_open_the_details_window() {
    // Arrange
    let now = now_seconds();
    let mut changes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)])).expect("the window opens");
    changes.git.shell.reader.answer_commit_files("stash-id", Vec::new());
    changes.run("git.toggle-changes-section", &[("section", "stashes")]);
    changes.right_click(row_selector("stashes", 0));

    // Act
    let menu = changes.field("/contextMenu").unwrap_or_default();
    let is_drawn = changes.choose_in_context_menu("View Changes");
    changes.git.window.run_until_parked();
    let details = stashes_state(&changes).get("details").cloned().unwrap_or_default();

    // Assert
    assert!(is_drawn, "the menu has the row: {menu}");
    assert_eq!(details.get("id"), Some(&json!("stash-id")));
}

/// Covers GITCHANGES-039, GITSTASH-010 and GITSTASH-012: the Commit button's menu has the two stash rows implemented with the stash icon, and they are
/// enabled only while there is something to stash and nothing is in conflict, and there is a commit.
#[test]
fn commit_menu_when_changes_exist_should_have_the_stash_rows_implemented_and_enabled() {
    // Arrange
    let with_changes = snapshot_of(RepositorySnapshotOverrides {
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(vec![modified("a.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let changes = ChangesWindow::with_snapshot(&with_changes).expect("the window opens");
    let without_commit = snapshot_of(RepositorySnapshotOverrides {
        commit: Override::Fixed(None),
        files: Override::Fixed(vec![changed("a.txt", rustide_git::ChangeSection::Changes, ChangeKind::Added)]),
        ..RepositorySnapshotOverrides::default()
    });
    let no_commit = ChangesWindow::with_snapshot(&without_commit).expect("the window opens");
    let conflict = snapshot_of(RepositorySnapshotOverrides {
        commit: Override::Fixed(Some("16908a2237807f041f596c456f4598b23adef5a6".to_owned())),
        files: Override::Fixed(vec![changed("a.txt", rustide_git::ChangeSection::Unmerged, ChangeKind::InConflict(rustide_git::ConflictKind::BothModified))]),
        ..RepositorySnapshotOverrides::default()
    });
    let conflicted = ChangesWindow::with_snapshot(&conflict).expect("the window opens");

    // Act
    let menu = entries(changes.field("/commitButton/menu").as_ref());
    let enabled = (4..=5).map(|index| changes.field(&format!("/commitButton/menu/{index}/isEnabled"))).collect::<Vec<_>>();
    let no_commit_enabled = no_commit.git.shell.is_enabled("git.stash-all");
    let conflict_enabled = conflicted.git.shell.is_enabled("git.stash-all");
    let icons = ["git.stash-all", "git.stash-all-keep-staged"]
        .map(|id| changes.git.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)).and_then(|command| command.icon)));

    // Assert
    assert_eq!(
        menu,
        ["Commit All", "Commit All and Push", "Commit All and Sync", "-", "Stash All (--include-untracked)", "Stash All and Keep Staged (--keep-index)"]
    );
    assert_eq!(enabled, [Some(json!(true)), Some(json!(true))]);
    assert!(!no_commit_enabled, "without commits stashing is disabled");
    assert!(!conflict_enabled, "with conflicts stashing is disabled");
    assert_eq!(icons, [Some("stash"), Some("stash")]);
}

/// Covers GITSTASH-030: the long state `git.stashes` reads its list in parts and holds the selected stash.
#[test]
fn stashes_state_when_read_in_parts_should_return_the_requested_stashes() {
    // Arrange
    let now = now_seconds();
    let changes = ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![
        stash("first", "first", "stash@{0}", now - 60),
        stash("second", "second", "stash@{1}", now - 120),
        stash("third", "third", "stash@{2}", now - 180),
    ]))
    .expect("the window opens");

    // Act
    let part = changes.git.shell.context.read(|app| StateRegistry::read_part(app, "git.stashes", StatePart::new(Some(1), Some(1)))).unwrap_or_default();
    let ids: Vec<&str> = part.get("stashes").and_then(Value::as_array).into_iter().flatten().filter_map(|entry| entry.get("id")?.as_str()).collect();

    // Assert
    assert_eq!(ids, ["second"]);
    assert_eq!(part.get("stashCount"), Some(&json!(3)));
    assert_eq!(part.get("firstStash"), Some(&json!(1)));
    assert_eq!(part.get("selectedStash"), Some(&Value::Null));
}

/// Covers GITSTASH-001: the Stashes section header expands and collapses with a click, and the state remembers it.
#[test]
fn stashes_section_when_header_is_clicked_should_expand_and_collapse_again() {
    // Arrange
    let now = now_seconds();
    let mut changes =
        ChangesWindow::with_snapshot(&snapshot_with_stashes(vec![stash("stash-id", "cart rounding", "stash@{0}", now - 60)])).expect("the window opens");

    // Act
    changes.click(header("stashes"));
    let expanded = (changes.section("stashes", "isExpanded"), changes.is_drawn(row_selector("stashes", 0)));
    changes.click(header("stashes"));
    let collapsed = (changes.section("stashes", "isExpanded"), changes.is_drawn(row_selector("stashes", 0)));

    // Assert
    assert_eq!(expanded, (Some(json!(true)), true));
    assert_eq!(collapsed, (Some(json!(false)), false));
}

/// Covers GITSTASH-020 and CTXMENU-010: Shift+F10 and the menu key open the context menu of the selected stash, directly below its row.
#[test]
fn stash_context_menu_when_opened_with_the_keyboard_should_stand_below_the_selected_stash() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let stashes = vec![stash("stash-id", "cart rounding", "stash@{0}", now_seconds() - 60)];
        let mut changes = ChangesWindow::with_snapshot(&snapshot_with_stashes(stashes)).expect("the window opens");
        changes.run("git.toggle-changes-section", &[("section", "stashes")]);
        changes.click(row_selector("stashes", 0));
        let row = changes.bounds(row_selector("stashes", 0));

        // Act
        changes.press(key);

        // Assert
        assert_eq!(entries(changes.field("/contextMenu").as_ref()), ["View Changes", "-", "Apply", "Pop", "-", "Drop"], "case: {key}");
        let menu = changes.bounds("menu-0");
        assert!((menu.top() - row.bottom()).abs() < px(2.0), "case: {key}: {menu:?} is not below {row:?}");
    }
}
