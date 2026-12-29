//! Behavior tests for working in the Git Changes window with the pointer and the keyboard (specs/git/git-changes.md, GITCHANGES-006, GITCHANGES-051 to
//! GITCHANGES-061, GITCHANGES-083 and GITCHANGES-084).

use std::time::Duration;

use gpui::px;
use rustide_git::{
    ChangeKind, ChangeSection, ConflictKind, GitOperation, OngoingOperation, OngoingOperationKind, RepositoryPath, Stash, fixtures::RepositorySnapshotOverrides,
};
use rustide_testkit::Override;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    changes_window::{
        ChangesWindow, MESSAGE_BOX, entries, header, in_conflict, joined, modified, row_part, row_selector, sample_files, sample_rows, snapshot_of, staged,
        tree,
    },
    git_shell::{changed, work_folder, work_path},
};

/// Returns what was started: the kind of operation and the paths it names.
fn started(changes: &ChangesWindow) -> Option<(&'static str, Vec<String>)> {
    let operation = changes.git.shell.next_operation()?;
    let names = |paths: &[RepositoryPath]| paths.iter().map(RepositoryPath::to_text).collect();
    match operation.operation() {
        GitOperation::Stage { paths } => Some(("stage", names(paths))),
        GitOperation::Unstage { paths } => Some(("unstage", names(paths))),
        GitOperation::StagePart { .. }
        | GitOperation::UnstagePart { .. }
        | GitOperation::Commit { .. }
        | GitOperation::SetIdentity { .. }
        | GitOperation::UndoChanges { .. }
        | GitOperation::Ignore { .. }
        | GitOperation::DeleteFile { .. }
        | GitOperation::Amend { .. }
        | GitOperation::Stash { .. }
        | GitOperation::ApplyStash { .. }
        | GitOperation::PopStash { .. }
        | GitOperation::DropStash { .. }
        | GitOperation::DropAllStashes
        | GitOperation::RestoreStash { .. }
        | GitOperation::Merge { .. }
        | GitOperation::Rebase { .. }
        | GitOperation::SwitchWithStash { .. }
        | GitOperation::CheckoutRemoteWithStash { .. }
        | GitOperation::CheckoutBranch { .. }
        | GitOperation::CheckoutRemoteBranch { .. }
        | GitOperation::CreateBranch { .. }
        | GitOperation::RenameBranch { .. }
        | GitOperation::DeleteBranch { .. }
        | GitOperation::RestoreBranch { .. }
        | GitOperation::Fetch { .. }
        | GitOperation::Pull { .. }
        | GitOperation::Push { .. }
        | GitOperation::PushTags { .. }
        | GitOperation::ForcePush { .. }
        | GitOperation::Sync { .. }
        | GitOperation::CommitAndPush { .. }
        | GitOperation::CommitAndSync { .. }
        | GitOperation::AbortOperation { .. }
        | GitOperation::ContinueOperation { .. }
        | GitOperation::SkipCommit { .. }
        | GitOperation::ResolveConflict { .. }
        | GitOperation::AcceptMerge { .. }
        | GitOperation::AddRemote { .. }
        | GitOperation::EditRemote { .. }
        | GitOperation::RemoveRemote { .. }
        | GitOperation::DeleteRemoteBranch { .. }
        | GitOperation::CheckoutCommit { .. }
        | GitOperation::RevertCommit { .. }
        | GitOperation::ResetBranch { .. }
        | GitOperation::CherryPickCommit { .. }
        | GitOperation::SquashCommits { .. }
        | GitOperation::NewTag { .. }
        | GitOperation::DeleteTag { .. }
        | GitOperation::PushTag { .. }
        | GitOperation::UnsetUpstream { .. }
        | GitOperation::AmendMessage { .. }
        | GitOperation::UndoBranchChange { .. } => None,
    }
}

/// Returns which buttons the row `index` of `section` shows.
fn buttons(changes: &mut ChangesWindow, section: &str, index: usize) -> Vec<&'static str> {
    ["undo-changes", "stage", "unstage"].into_iter().filter(|button| changes.is_drawn(row_part(section, index, button))).collect()
}

/// Returns `names` as [`entries`] writes commands that are not implemented.
fn later(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| if *name == "-" { "-".to_owned() } else { format!("{name} (not implemented)") }).collect()
}

/// Returns the rows of the context menu without its separators.
fn context_rows(changes: &ChangesWindow) -> Vec<String> {
    entries(changes.field("/contextMenu").as_ref()).into_iter().filter(|row| row != "-").collect()
}

/// Covers GITCHANGES-052 and GITCONFLICT-011: the row under the pointer has the buttons of its section, and no other row has any.
#[test]
fn row_when_the_pointer_is_on_it_should_show_its_buttons() {
    // Arrange
    let files = vec![in_conflict("clash.txt"), staged("src/a.txt"), modified("src/b.txt"), changed("src/new.txt", ChangeSection::Changes, ChangeKind::Added)];
    let cases = [
        ("unmerged", 1, vec![]),
        ("staged", 0, vec!["unstage"]),
        ("staged", 1, vec!["unstage"]),
        ("staged", 2, vec!["unstage"]),
        ("changes", 0, vec!["undo-changes", "stage"]),
        ("changes", 1, vec!["undo-changes", "stage"]),
        ("changes", 2, vec!["undo-changes", "stage"]),
        ("changes", 3, vec!["stage"]),
    ];
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");

    for (section, index, expected) in cases {
        changes.git.point_at(MESSAGE_BOX);
        let before = buttons(&mut changes, section, index);

        // Act
        changes.git.point_at(row_selector(section, index));

        // Assert
        assert_eq!((before, buttons(&mut changes, section, index)), (Vec::new(), expected), "case: {section} {index}");
        for (other_section, other_index) in [("staged", 0), ("staged", 1), ("changes", 0), ("changes", 1), ("changes", 2)] {
            if (other_section, other_index) != (section, index) {
                assert_eq!(buttons(&mut changes, other_section, other_index), [""; 0], "case: {section} {index}, row: {other_section} {other_index}");
            }
        }
    }
}

/// Covers GITCHANGES-052: the buttons stand left of the letter, at the same place in a folder, and undoing is marked because it comes later.
#[test]
fn row_when_the_pointer_is_on_a_file_should_have_the_buttons_left_of_its_letter() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("src/one.txt")]).expect("the window opens");
    let wash = Theme::dark().colors.not_implemented_icon_wash;

    // Act
    changes.git.point_at(row_selector("changes", 1));
    let in_folder = ["undo-changes", "stage"].map(|button| changes.bounds(row_part("changes", 1, button)).center().x);
    changes.git.point_at(row_selector("changes", 2));
    let [undo, stage, letter] = ["undo-changes", "stage", "letter"].map(|part| changes.bounds(row_part("changes", 2, part)));
    let washes = changes.git.boxes_painted(wash);

    // Assert
    assert!(undo.right() <= stage.left() && stage.right() <= letter.left(), "left to right: {undo:?}, {stage:?}, {letter:?}");
    assert_eq!(in_folder, [undo.center().x, stage.center().x]);
    assert!(!washes.iter().any(|marked| marked.intersects(&undo) || marked.intersects(&stage)), "both buttons work since stage 2: {washes:?}");
}

/// Covers GITCHANGES-060, GITCHANGES-061 and GITCHANGES-006: each button stages or unstages what its row or header stands for, and the header stays as it is.
#[test]
fn buttons_when_clicked_should_stage_or_unstage_what_they_stand_for() {
    // Arrange
    let files = vec![staged("src/a.txt"), staged("top.txt"), modified("src/b.txt"), modified("src/c.txt"), modified("top.txt")];
    let all = ["src/b.txt", "src/c.txt", "top.txt"];
    let of_row = |section, index, button| (Some(row_selector(section, index)), row_part(section, index, button));
    let cases = [
        (of_row("changes", 2, "stage"), "stage", all.get(..1)),
        (of_row("changes", 1, "stage"), "stage", all.get(..2)),
        (of_row("changes", 0, "stage"), "stage", all.get(..)),
        (of_row("staged", 1, "unstage"), "unstage", Some(&["src/a.txt"][..])),
        ((None, "git.stage-all-button"), "stage", all.get(..)),
        ((None, "git.unstage-all-button"), "unstage", Some(&["src/a.txt", "top.txt"][..])),
    ];

    for ((row, button), kind, paths) in cases {
        let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");
        if let Some(selector) = row {
            changes.git.point_at(selector);
        }

        // Act
        changes.click(button);

        // Assert
        let expected = paths.unwrap_or_default().iter().map(|path| (*path).to_owned()).collect();
        assert_eq!(started(&changes), Some((kind, expected)), "case: {button}");
        let are_expanded = ["staged", "changes"].map(|section| changes.section(section, "isExpanded"));
        assert_eq!(are_expanded, [const { Some(Value::Bool(true)) }; 2], "case: {button}");
        assert!(changes.git.shell.open_paths().is_empty(), "case: {button}");
    }
}

/// Covers GITCHANGES-053 and GITCHANGES-054: a click selects a row, its chevron collapses a folder, and a double click opens a new file or turns a folder
/// around.
#[test]
fn click_when_rows_are_clicked_should_select_toggle_and_open() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let [folder, file] = ["src", "logo.png"].map(|name| changes.index_of("changes", name).expect("the row is there"));

    // Act
    changes.click_row("changes", file);
    let after_click = (changes.selected("changes"), changes.git.shell.open_paths().len());
    changes.double_click(row_selector("changes", file));
    let opened = changes.git.shell.open_paths();
    changes.click(row_part("changes", folder, "chevron"));
    let collapsed = changes.row("changes", "src", "isExpanded");
    changes.double_click(row_selector("changes", folder));

    // Assert
    assert_eq!(after_click, (vec!["logo.png".to_owned()], 0));
    assert_eq!(opened, [work_path("samples/images/logo.png")]);
    assert_eq!(collapsed, Some(json!(false)));
    assert_eq!(changes.outline("changes"), sample_rows(), "the folder is open again");
}

/// Covers GITCHANGES-054: a double click on a deleted file says that there is nothing to open.
#[test]
fn double_click_when_the_file_is_deleted_should_say_so_in_the_message_bar() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let file = changes.index_of("changes", "Basket.cs").expect("the row is there");

    // Act
    changes.double_click(row_selector("changes", file));

    // Assert
    assert!(changes.bar_text().contains("Basket.cs") && changes.bar_text().contains("deleted"), "message bar: {}", changes.bar_text());
    assert_eq!(changes.git.shell.open_paths().len(), 0);
}

/// Covers GITCHANGES-053: the keys move the selection in one section, collapse and expand, and Enter runs the default action. Delete does nothing.
#[test]
fn keys_when_a_tree_has_the_focus_should_move_and_open() {
    // Arrange
    let files = sample_files().into_iter().chain([staged("only.txt")]).collect();
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    let top = work_folder().display().to_string();
    let images = joined("samples/images");
    changes.click_row("changes", 0);
    let steps = [
        ("down", &*images),
        ("down", "logo.png"),
        ("left", &images),
        ("left", &images),
        ("down", "src"),
        ("up", &images),
        ("right", &images),
        ("right", "logo.png"),
        ("end", "Readme.md"),
        ("down", "Readme.md"),
        ("home", &top),
        ("up", &top),
        ("pagedown", "Readme.md"),
        ("pageup", &top),
    ];

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        changes.press(key);

        // Assert
        assert_eq!(changes.selected("changes"), [expected], "step {index}: {key}");
    }
    changes.press("down down enter");
    let opened = changes.git.shell.open_paths();
    changes.click_row("changes", 2);
    changes.press("delete");
    assert_eq!(opened, [work_path("samples/images/logo.png")]);
    assert!(changes.git.shell.next_operation().is_none(), "Delete does nothing");
    assert_eq!((changes.outline("changes"), changes.bar_text()), (sample_rows(), String::new()));
    assert_eq!(changes.selected("staged"), [""; 0], "the other section has its own selection");
}

/// Covers GITCHANGES-053: the next row comes into view.
#[test]
fn keys_when_the_next_row_is_out_of_view_should_scroll_to_it() {
    // Arrange
    let files = (0..300).map(|index| modified(&format!("{index:03}.txt"))).collect();
    let mut changes = ChangesWindow::with_files(files).expect("the window opens");
    changes.click_row("changes", 0);

    // Act
    changes.press("pagedown");
    let page = changes.selected("changes").first().and_then(|name| changes.index_of("changes", name)).expect("a row is selected");
    let is_page_drawn = changes.is_drawn(row_selector("changes", page));
    changes.press("end");
    let is_end_drawn = changes.is_drawn(row_selector("changes", 300));
    changes.press("home");

    // Assert
    assert!((10..100).contains(&page), "about as many rows as are in view: {page}");
    assert_eq!((is_page_drawn, is_end_drawn, changes.is_drawn(row_selector("changes", 0))), (true, true, true));
}

/// Covers GITCHANGES-052: the row that the keyboard is on has the same buttons as the one under the pointer.
#[test]
fn row_when_the_keyboard_is_on_it_should_show_its_buttons() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("a.txt"), modified("b.txt")]).expect("the window opens");
    changes.click_row("changes", 0);
    changes.git.point_at(MESSAGE_BOX);

    // Act
    changes.press("down");
    let on_the_row = [0, 1, 2].map(|index| buttons(&mut changes, "changes", index));
    changes.show();
    let elsewhere = buttons(&mut changes, "changes", 1);

    // Assert
    assert_eq!(on_the_row, [vec![], vec!["undo-changes", "stage"], vec![]]);
    assert_eq!(elsewhere, [""; 0], "the keyboard is in the message box now");
}

/// Covers GITCHANGES-053: Tab goes from part to part, from the top of the window to its sections one after the other.
#[test]
fn tab_when_pressed_again_and_again_should_reach_the_trees_in_their_order() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![in_conflict("clash.txt"), staged("one.txt"), modified("two.txt")]).expect("the window opens");
    let mut reached: Vec<&str> = Vec::new();
    changes.show();

    // Act
    for _ in 0..40 {
        changes.press("tab home");
        for section in ["changes", "staged", "unmerged"] {
            if !reached.contains(&section) && !changes.selected(section).is_empty() {
                reached.push(section);
            }
        }
    }

    // Assert
    assert_eq!(reached, ["unmerged", "staged", "changes"]);
    assert_eq!(changes.message(), "", "Tab is not typed");
}

/// Covers GITCHANGES-083: a right click selects the file and opens its menu, whose rows depend on what happened to the file. What comes later is marked.
#[test]
fn context_menu_when_a_file_is_right_clicked_should_have_the_rows_for_it() {
    // Arrange
    let files = vec![
        staged("staged.txt"),
        changed("deleted.txt", ChangeSection::Changes, ChangeKind::Deleted),
        modified("modified.txt"),
        changed("new.txt", ChangeSection::Changes, ChangeKind::Added),
    ];
    let now = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
    let compare = |compared: &'static str, annotate: &'static str| [later(&["-", "View History"]), now(&[compared, annotate, "-"])].concat();
    let of_known =
        |annotate: &'static str| [now(&["Undo Changes"]), compare("Compare with Unmodified...", annotate), now(&["Ignore and Untrack item"])].concat();
    let cases = [
        (
            "staged",
            "staged.txt",
            [now(&["Open", "Unstage"]), compare("Compare with Unmodified...", "Blame (Annotate)"), now(&["Ignore and Untrack item"])].concat(),
        ),
        ("changes", "modified.txt", [now(&["Open", "Stage"]), of_known("Blame (Annotate)")].concat()),
        ("changes", "deleted.txt", [now(&["Open (disabled)", "Stage"]), of_known("Blame (Annotate) (disabled)")].concat()),
        (
            "changes",
            "new.txt",
            [
                now(&["Open", "Stage"]),
                compare("Compare with Unmodified... (disabled)", "Blame (Annotate) (disabled)"),
                now(&["Delete", "Ignore this local item", "Ignore this extension"]),
            ]
            .concat(),
        ),
    ];

    for (section, name, expected) in cases {
        let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");
        let index = changes.index_of(section, name).expect("the row is there");

        // Act
        changes.right_click(row_selector(section, index));

        // Assert
        assert_eq!(changes.selected(section), [name]);
        assert_eq!((changes.field("/isContextMenuOpen"), changes.is_drawn("menu-0")), (Some(json!(true)), true), "case: {name}");
        assert_eq!(entries(changes.field("/contextMenu").as_ref()), expected, "case: {name}");
        let rows = changes.field("/contextMenu").unwrap_or_default();
        let delete = rows.as_array().into_iter().flatten().find(|row| row.get("label") == Some(&json!("Delete")));
        assert!(delete.is_none_or(|row| row.get("shortcut") == Some(&Value::Null)), "the key Delete does nothing here: {delete:?}");
    }
}

/// Covers GITCHANGES-083 and GITCHANGES-060: the menu opens with the keyboard too, and its rows act on the selected file.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_act_on_the_selected_file() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
        let index = changes.index_of("changes", "Cart.cs").expect("the row is there");
        changes.click_row("changes", index);

        // Act
        changes.press(key);
        let is_open = changes.field("/isContextMenuOpen");
        let is_chosen = changes.choose_in_context_menu("Stage");

        // Assert
        assert_eq!((is_open, is_chosen), (Some(json!(true)), true), "case: {key}");
        assert_eq!(started(&changes), Some(("stage", vec!["src/Cart.cs".to_owned()])), "case: {key}");
        assert_eq!(changes.field("/isContextMenuOpen"), Some(json!(false)), "case: {key}");
    }
}

/// Covers GITCHANGES-083: with another key held, the keys for the menu are those of the system or of another command, as in every other window.
#[test]
fn context_menu_when_another_key_is_held_should_stay_closed() {
    for key in ["ctrl-shift-f10", "alt-menu", "cmd-shift-f10", "cmd-menu"] {
        // Arrange
        let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
        let index = changes.index_of("changes", "Cart.cs").expect("the row is there");
        changes.click_row("changes", index);

        // Act
        changes.press(key);

        // Assert
        assert_eq!(changes.field("/isContextMenuOpen"), Some(json!(false)), "case: {key}");
    }
}

/// Covers GITCHANGES-090: without a path, staging is about Changes and unstaging about Staged Changes, and opening about the section that had the focus last.
#[test]
fn commands_when_both_sections_have_a_selection_should_act_on_the_section_they_are_for() {
    for (other, focused) in [("staged", "changes"), ("changes", "staged")] {
        for (command, kind, path) in [("git.stage", "stage", "changes.txt"), ("git.unstage", "unstage", "staged.txt")] {
            // Arrange
            let mut changes = ChangesWindow::with_files(vec![staged("staged.txt"), modified("changes.txt")]).expect("the window opens");
            changes.click_row(other, 1);
            changes.click_row(focused, 1);
            changes.click(MESSAGE_BOX);

            // Act
            changes.run("git.open-changed-file", &[]);
            changes.run(command, &[]);

            // Assert
            assert_eq!(changes.git.shell.open_paths(), [work_path(&format!("{focused}.txt"))], "case: {focused}");
            assert_eq!(started(&changes), Some((kind, vec![path.to_owned()])), "case: {focused}");
        }
    }
}

/// Covers GITCHANGES-084: the menu of a folder and of the repository row has no rows for single files, but collapses and expands everything below.
#[test]
fn context_menu_when_a_folder_is_right_clicked_should_collapse_and_expand_all() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![staged("src/a.txt"), modified("src/deep/b.txt"), modified("src/c.txt")]).expect("the window opens");
    let before = changes.outline("changes");

    // Act
    let [of_staged, of_folder, of_repository] = [("staged", 0), ("changes", 1), ("changes", 0)].map(|(section, index)| {
        changes.right_click(row_selector(section, index));
        let rows = context_rows(&changes);
        changes.press("escape");
        rows
    });
    changes.right_click(row_selector("changes", 0));
    changes.choose_in_context_menu("Collapse All");
    let collapsed = changes.outline("changes").len();
    changes.right_click(row_selector("changes", 0));
    changes.choose_in_context_menu("Expand All");

    // Assert
    let expected = ["Stage", "Undo Changes", "View History (not implemented)", "Collapse All", "Expand All"];
    assert_eq!((of_folder, of_repository), (expected.map(str::to_owned).to_vec(), expected.map(str::to_owned).to_vec()));
    assert_eq!(of_staged, ["Unstage", "View History (not implemented)", "Collapse All", "Expand All"]);
    assert!(collapsed < before.len(), "fewer rows than before: {collapsed}, {before:?}");
    assert_eq!(changes.outline("changes"), before);
    assert_eq!(changes.outline("staged").len(), 3, "the other section stays as it is");
}

/// Covers GITCHANGES-080 and GITBASE-070: the menu of a section opens under its button, and all its rows work.
#[test]
fn section_menu_when_its_button_is_clicked_should_show_its_rows() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let button = "git-section-changes-menu-button";

    // Act
    let rows = entries(changes.section("changes", "buttons").as_ref().and_then(|buttons| buttons.pointer("/1/dropDown/rows")));
    changes.click(button);

    // Assert
    let (menu, opener, section) = (changes.bounds("menu-0"), changes.bounds(button), changes.bounds(header("changes")));
    assert_eq!(rows, ["Open File as Default Action", "-", "Switch to List View", "-", "Show Filter"]);
    assert!(menu.top() >= opener.bottom() - px(1.0) && opener.bottom() <= section.bottom() + px(1.0), "below its button: {menu:?}, {opener:?}, {section:?}");
    assert_eq!(changes.section("changes", "isExpanded"), Some(json!(true)), "the header was not clicked");
}

/// Covers GITCHANGES-051: the tooltip of a row opens below it.
#[test]
fn tooltip_when_the_pointer_rests_on_a_row_should_open_below_it() {
    // Arrange
    let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
    let row = row_selector("changes", 2);

    // Act
    changes.git.point_at(row);
    changes.git.shell.pass(Duration::from_secs(2));

    // Assert
    let (tooltip, row_bounds) = (changes.bounds("tooltip"), changes.bounds(row));
    assert!(tooltip.top() >= row_bounds.bottom(), "below the row: {tooltip:?}, {row_bounds:?}");
}

/// Covers GITCONFLICT-012: a double click on a file in conflict that a side has deleted opens what is left of it in the editor.
#[test]
fn double_click_when_a_side_deleted_the_file_in_conflict_should_open_it() {
    // Arrange
    let deleted = changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::DeletedByIncoming));
    let mut changes = ChangesWindow::with_files(vec![deleted]).expect("the window opens");
    let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

    // Act
    changes.double_click(row_selector("unmerged", row));

    // Assert
    assert_eq!(changes.git.shell.open_paths(), [work_path("clash.txt")]);
}

/// Covers GITCONFLICT-020, GITCONFLICT-021, GITBASE-070 and COMPARE-076: a file in conflict has its own context menu, and
/// Stage stages the file as resolved.
#[test]
fn context_menu_when_a_file_in_conflict_is_right_clicked_should_offer_open_and_stage() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![in_conflict("clash.txt")]).expect("the window opens");
    let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

    // Act
    changes.right_click(row_selector("unmerged", row));
    let rows = context_rows(&changes);
    let chosen = changes.choose_in_context_menu("Stage");

    // Assert
    let expected = [
        "Open".to_owned(),
        "Merge...".to_owned(),
        "Compare Current and Incoming".to_owned(),
        "Compare Current (Local)".to_owned(),
        "Compare Incoming (Remote)".to_owned(),
        "Keep Current (Local)".to_owned(),
        "Take Incoming (Remote)".to_owned(),
        "Stage".to_owned(),
    ];
    assert_eq!(rows, expected);
    assert!(chosen, "the menu holds Stage");
    assert_eq!(started(&changes), Some(("stage", vec!["clash.txt".to_owned()])));
}

/// Covers GITCONFLICT-020: a file that one side deleted has no merge editor in its menu, and its rows say what becomes of the file.
#[test]
fn context_menu_when_a_side_deleted_the_file_should_offer_to_keep_or_delete_it() {
    let cases = [
        (ConflictKind::DeletedByIncoming, ["Open", "Compare Current (main)", "View Incoming (harvest)", "Keep File (main)", "Delete File (harvest)", "Stage"]),
        (ConflictKind::DeletedByCurrent, ["Open", "View Current (main)", "Compare Incoming (harvest)", "Delete File (main)", "Keep File (harvest)", "Stage"]),
    ];
    for (conflict, expected) in cases {
        // Arrange
        let operation = OngoingOperation { kind: OngoingOperationKind::Merge, step: None, current: "main".to_owned(), incoming: "harvest".to_owned() };
        let snapshot = snapshot_of(RepositorySnapshotOverrides {
            ongoing_operation: Override::Fixed(Some(operation)),
            files: Override::Fixed(vec![changed("clash.txt", ChangeSection::Unmerged, ChangeKind::InConflict(conflict))]),
            ..RepositorySnapshotOverrides::default()
        });
        let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
        let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

        // Act
        changes.right_click(row_selector("unmerged", row));

        // Assert
        assert_eq!(context_rows(&changes), expected, "{conflict:?}");
    }
}

/// Covers GITCONFLICT-020: in a conflict from applying stashed changes the sides are "Ours" and "Theirs".
#[test]
fn context_menu_when_the_conflict_is_from_a_stash_should_name_ours_and_theirs() {
    // Arrange
    let stash = Stash {
        id: "3f1c2a".to_owned(),
        subject: "On main: mine".to_owned(),
        message: "mine".to_owned(),
        branch: "main".to_owned(),
        date: "2026-12-21 09:29:03 +0200".to_owned(),
        timestamp: 1_800_000_000,
        place: "stash@{0}".to_owned(),
        base_commit: "16908a".to_owned(),
        file_count: 1,
    };
    let snapshot = snapshot_of(RepositorySnapshotOverrides {
        ongoing_operation: Override::Fixed(None),
        stashes: Override::Fixed(vec![stash]),
        files: Override::Fixed(vec![in_conflict("clash.txt")]),
        ..RepositorySnapshotOverrides::default()
    });
    let mut changes = ChangesWindow::with_snapshot(&snapshot).expect("the window opens");
    let row = changes.index_of("unmerged", "clash.txt").expect("the row is there");

    // Act
    changes.right_click(row_selector("unmerged", row));

    // Assert
    let rows = context_rows(&changes);
    assert!(rows.contains(&"Keep Current (Ours)".to_owned()) && rows.contains(&"Take Incoming (Theirs)".to_owned()), "{rows:?}");
}

/// Covers GITCHANGES-052 and THEMEDARK-167: the row under the pointer has the fill of the Git changes tree across the row, and no other row has it.
#[test]
fn row_when_the_pointer_rests_on_it_should_have_the_fill_of_the_changes_tree() {
    // Arrange
    let mut changes = ChangesWindow::with_files(vec![modified("src/one.txt")]).expect("the window opens");
    let file = changes.index_of("changes", "one.txt").expect("the row is in the tree");
    let selector = row_selector("changes", file);
    let row = changes.bounds(selector);

    // Act
    changes.git.point_at(selector);
    let fills = changes.git.boxes_painted(Theme::dark().colors.git_tree_row_hover_fill);

    // Assert
    assert!(
        fills.iter().any(|fill| fill.intersects(&row)
            && fill.size.width >= row.size.width - px(2.0)
            && fill.top() >= row.top() - px(1.0)
            && fill.bottom() <= row.bottom() + px(1.0)),
        "the row has the fill across it: {row:?}, {fills:?}"
    );
}

/// Covers GITCHANGES-083 and CTXMENU-010: with the keyboard the menu opens directly below the row of the selected file.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_stand_below_the_selected_file() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let mut changes = ChangesWindow::with_files(sample_files()).expect("the window opens");
        let index = changes.index_of("changes", "Cart.cs").expect("the row is there");
        changes.click_row("changes", index);
        let row = changes.bounds(row_selector("changes", index));

        // Act
        changes.press(key);

        // Assert
        let menu = changes.bounds("menu-0");
        assert!((menu.top() - row.bottom()).abs() < px(2.0), "case: {key}: {menu:?} is not below {row:?}");
        assert!(menu.left() >= changes.bounds(tree("changes")).left() - px(1.0), "case: {key}: {menu:?} is not in the tree");
    }
}

/// Covers GITLINK-041 and GITCHANGES-083: the last commit does not have a new file that is staged either, so nobody can be named for its lines.
#[test]
fn context_menu_when_the_file_is_new_and_staged_should_disable_the_notes() {
    // Arrange
    let files = vec![changed("new.txt", ChangeSection::Staged, ChangeKind::Added), staged("staged.txt")];
    let mut told = Vec::new();

    for name in ["new.txt", "staged.txt"] {
        let mut changes = ChangesWindow::with_files(files.clone()).expect("the window opens");
        let index = changes.index_of("staged", name).expect("the row is there");

        // Act
        changes.right_click(row_selector("staged", index));
        told.push(entries(changes.field("/contextMenu").as_ref()).into_iter().find(|row| row.starts_with("Blame")));
    }

    // Assert
    assert_eq!(told, [Some("Blame (Annotate) (disabled)".to_owned()), Some("Blame (Annotate)".to_owned())]);
}
