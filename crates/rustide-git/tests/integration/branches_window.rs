//! Integration tests for the branch picker and the branch dialogs in windows (specs/git/branches.md, GITBRANCH-001 to GITBRANCH-011, GITBRANCH-040 to
//! GITBRANCH-050, GITBRANCH-070, GITBRANCH-071).

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, VisualTestContext, px, size};
use rustide_git::{fixtures::TestRepository, register_git_changes_window};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    branches_support::{
        branch_dialog, branches, finish_all, finish_branch_reading, repository_with_remote, repository_with_two_branches, shell_with_repository,
    },
    git_shell::{GitShell, field},
    git_window::GitWindow,
};

/// Opens the main window with the Git Changes window around `shell`, 1800 by 1000 pixels large, and shows it.
#[expect(clippy::expect_used, reason = "the main window with the Git Changes window must open, or the test that asks for it fails")]
fn window_with_changes(shell: GitShell) -> GitWindow {
    let mut window =
        GitWindow::with_tool_windows(shell, |app, service, docking| register_git_changes_window(app, service, docking).map_err(|error| error.to_string()))
            .expect("the changes window registers");
    window.shell.run("view.git-changes", &[]);
    window.window.simulate_resize(size(px(1_800.0), px(1_000.0)));
    window.window.run_until_parked();
    window
}

/// Opens the branch picker from the branch box of the Git Changes window and waits until the branches are read and the picker is drawn.
fn open_picker(window: &mut GitWindow) {
    assert!(window.click("git-branch-box"), "the branch box is drawn");
    finish_branch_reading(&mut window.shell);
    window.window.run_until_parked();
}

/// Presses `keys` in the main window.
fn press(window: &mut GitWindow, keys: &str) {
    window.window.simulate_keystrokes(keys);
    window.window.run_until_parked();
}

/// Types `text` into the main window.
fn type_text(window: &mut GitWindow, text: &str) {
    window.window.simulate_input(text);
    window.window.run_until_parked();
}

/// Right-clicks the middle of the element with the debug selector `selector` in the main window.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
fn right_click(window: &mut GitWindow, selector: &'static str) {
    let bounds = window.bounds(selector).unwrap_or_else(|| panic!("{selector} is drawn"));
    let position = bounds.center();
    let modifiers = Modifiers::none();
    window.window.simulate_mouse_move(position, None, modifiers);
    window.window.simulate_event(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false });
    window.window.simulate_event(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 });
    window.window.run_until_parked();
}

/// Returns the row of `state`'s context menu with the label `label`.
fn menu_row<'a>(state: &'a Value, label: &str) -> Option<&'a Value> {
    state.get("contextMenu")?.as_array()?.iter().find(|row| row.get("label") == Some(&json!(label)))
}

/// Returns the window of the dialog that is open beside the main window `window`, once it has drawn.
fn dialog_window(window: &mut GitWindow) -> Option<VisualTestContext> {
    window.window.run_until_parked();
    window.shell.context.run_until_parked();
    let main = window.window.update(|window, _| window.window_handle());
    let handle = window.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &window.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element with the debug selector `selector` in `dialog`.
fn click_in(dialog: &mut VisualTestContext, selector: &'static str) -> bool {
    let Some(bounds) = dialog.debug_bounds(selector) else { return false };
    dialog.simulate_click(bounds.center(), Modifiers::none());
    dialog.run_until_parked();
    true
}

/// Covers GITBRANCH-001, GITBRANCH-002, GITBRANCH-004, GITBRANCH-005, GITBRANCH-006, GITBRANCH-007 and GITBRANCH-020: clicking the branch box opens the
/// picker directly under it, wider than it, with the box lighter; the rows are there and a click checks a branch out and closes the picker.
#[test]
fn branch_box_when_clicked_should_show_the_picker_under_it_and_a_click_on_a_row_should_check_out() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    let box_bounds = window.bounds("git-branch-box").expect("the branch box is drawn");
    let before_fills = window.boxes_painted(rustide_theme::Theme::dark().colors.git_branch_box_fill);
    assert!(before_fills.iter().any(|fill| fill.intersects(&box_bounds)), "the branch box has its closed fill: {before_fills:?}");

    // Act
    open_picker(&mut window);
    let state = branches(&window.shell);
    let panel = window.bounds("git-branch-picker-panel").expect("the picker is drawn");
    let row0 = window.bounds("git-branch-picker-row-0");
    let row1 = window.bounds("git-branch-picker-row-1");
    let panel_fill = window.boxes_painted(rustide_theme::Theme::dark().colors.git_branch_picker_fill);
    let clicked = window.click("git-branch-picker-row-0");
    finish_all(&mut window.shell);
    window.window.run_until_parked();

    // Assert
    assert_eq!(state.get("isPickerOpen"), Some(&json!(true)));
    assert_eq!(state.get("pickerPlace"), Some(&json!("branch-box")));
    assert_eq!((panel.size.width, panel.size.height), (px(400.0), px(425.0)));
    assert!((panel.left() - box_bounds.left()).abs() <= px(1.0), "the left borders are in line: {panel:?}, {box_bounds:?}");
    assert!((panel.top() - box_bounds.bottom()).abs() <= px(1.0), "it starts directly under the box's bottom border: {panel:?}, {box_bounds:?}");
    assert!(panel.right() > box_bounds.right(), "it is wider than the box");
    let covers = |bounds: &gpui::Bounds<gpui::Pixels>, at: gpui::Point<gpui::Pixels>| {
        at.x >= bounds.left() && at.x <= bounds.right() && at.y >= bounds.top() && at.y <= bounds.bottom()
    };
    assert!(panel_fill.iter().any(|fill| covers(fill, panel.center())), "the picker has its fill");
    let row0 = row0.expect("the first row is drawn");
    let row1 = row1.expect("the second row is drawn");
    assert_eq!(row0.left(), panel.left() + px(2.0), "the highlighted row's box starts 2 px inside");
    assert_eq!(row0.right(), panel.right() - px(18.0), "and ends 18 px before the right border");
    assert_eq!(row1.size.height, px(26.0), "a row is 26 px high");
    assert!(clicked, "the feature row is drawn");
    assert_eq!(repository.git(["branch", "--show-current"]).ok().as_deref(), Some("feature"));
    assert_eq!(branches(&window.shell).get("isPickerOpen"), Some(&json!(false)));
}

/// Covers GITBRANCH-008, GITBRANCH-009 and GITBRANCH-020: the filter box has the focus when the picker opens, typing filters the rows, and Down and Enter
/// check the chosen branch out. Esc closes the picker.
#[test]
fn branch_picker_when_opened_should_focus_the_filter_and_take_the_keys() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);

    // Act
    type_text(&mut window, "feat");
    let filter = branches(&window.shell).get("pickerFilter").cloned();
    let no_match_drawn = {
        type_text(&mut window, "zzz");
        let empty = window.bounds("git-branch-picker-empty").is_some();
        press(&mut window, "ctrl-a backspace");
        empty
    };
    type_text(&mut window, "feat");
    press(&mut window, "down");
    press(&mut window, "enter");
    finish_all(&mut window.shell);
    window.window.run_until_parked();
    let branch = repository.git(["branch", "--show-current"]).ok();

    // Assert
    assert_eq!(filter, Some(json!("feat")));
    assert!(no_match_drawn, "the empty text is drawn when no branch matches");
    assert_eq!(branch.as_deref(), Some("feature"));
    assert_eq!(branches(&window.shell).get("isPickerOpen"), Some(&json!(false)));
}

/// Covers GITBRANCH-001, GITBRANCH-009, GITBRANCH-011 and GITBRANCH-070: Ctrl+Tab changes the tab, Shift+F10 opens the context menu of the current row
/// with its disabled rows, Esc closes the menu first and then the picker, and Ctrl+Tab keeps the filter text.
#[test]
fn branch_picker_keys_when_pressed_should_change_the_tab_open_the_context_menu_and_close() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);
    type_text(&mut window, "a");

    // Act
    press(&mut window, "ctrl-tab");
    let tab = branches(&window.shell).get("pickerTab").cloned();
    let filter_kept = branches(&window.shell).get("pickerFilter").cloned();
    press(&mut window, "ctrl-tab");
    press(&mut window, "shift-f10");
    let menu_state = branches(&window.shell);
    let menu_drawn = window.bounds("menu-0").is_some();
    press(&mut window, "escape");
    let after_first_escape = branches(&window.shell);
    press(&mut window, "escape");
    let after_second_escape = branches(&window.shell);

    // Assert
    assert_eq!(tab, Some(json!("remotes")));
    assert_eq!(filter_kept, Some(json!("a")));
    assert_eq!(menu_state.get("isContextMenuOpen"), Some(&json!(true)));
    assert!(menu_drawn, "the menu is drawn");
    let checkout = menu_row(&menu_state, "Checkout").expect("Checkout is listed");
    let rename = menu_row(&menu_state, "Rename").expect("Rename is listed");
    let delete = menu_row(&menu_state, "Delete").expect("Delete is listed");
    let merge = menu_row(&menu_state, "Merge into Current Branch").expect("Merge is listed");
    let rebase = menu_row(&menu_state, "Rebase Current Branch onto").expect("Rebase is listed");
    let compare = menu_row(&menu_state, "Compare with Current Branch...").expect("Compare is listed");
    let pin = menu_row(&menu_state, "Pin to Top").expect("Pin to Top is listed");
    assert_eq!(checkout.get("isEnabled"), Some(&json!(false)), "the current branch cannot be checked out");
    assert_eq!(merge.get("isEnabled"), Some(&json!(false)));
    assert_eq!(rebase.get("isEnabled"), Some(&json!(false)));
    assert_eq!(compare.get("isEnabled"), Some(&json!(false)));
    assert_eq!(delete.get("isEnabled"), Some(&json!(false)));
    assert_eq!(rename.get("isEnabled"), Some(&json!(true)));
    assert_eq!(pin.get("isEnabled"), Some(&json!(true)));
    assert_eq!(merge.get("isImplemented"), Some(&json!(true)), "merging works since stage 5");
    assert_eq!(rebase.get("isImplemented"), Some(&json!(true)), "rebasing works since stage 5");
    assert_eq!(pin.get("isImplemented"), Some(&json!(false)));
    assert_eq!(after_first_escape.get("isContextMenuOpen"), Some(&json!(false)));
    assert_eq!(after_first_escape.get("isPickerOpen"), Some(&json!(true)), "Esc closes the menu first");
    assert_eq!(after_second_escape.get("isPickerOpen"), Some(&json!(false)), "then the picker");
}

/// Covers COMPARE-106 and GITBRANCH-011: a branch of the server that is called like a local one is the one that its row compares.
#[test]
fn branch_picker_when_a_local_branch_is_called_like_one_of_the_server_should_compare_the_chosen_one() {
    // Arrange
    let repository = repository_with_remote();
    repository.git(["update-ref", "refs/heads/origin/topic", "main"]).expect("git works");
    let topic = repository.git(["rev-parse", "refs/remotes/origin/topic"]).expect("git works");
    let mut window = window_with_changes(shell_with_repository(&repository));
    open_picker(&mut window);
    press(&mut window, "ctrl-tab");
    let shown = branches(&window.shell);
    let is_topic = |row: &&Value| row.get("name") == Some(&json!("origin/topic")) && row.get("isRemote") == Some(&json!(true));
    let is_remote = |row: &&Value| row.get("isRemote") == Some(&json!(true));
    let remotes = shown.get("branches").and_then(Value::as_array).cloned().unwrap_or_default();
    let row = remotes.iter().filter(is_remote).position(|entry| is_topic(&entry)).unwrap_or_else(|| panic!("the branch is listed: {shown}"));
    right_click(&mut window, format!("git-branch-picker-row-{row}").leak());
    let menu = branches(&window.shell).get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default();
    let index = menu.iter().position(|entry| entry.get("command") == Some(&json!("git.compare-with-current-branch"))).expect("the menu has the row");
    let has_rename = menu.iter().any(|entry| entry.get("label") == Some(&json!("Rename")));

    // Act
    let is_drawn = window.click(format!("menu-0-row-{index}").leak());

    // Assert
    let files = |shell: &GitShell| shell.context.read(|app| StateRegistry::read(app, "comparison.files")).unwrap_or_default();
    window.shell.wait_until("both are read", |waiting| files(waiting).get("isReading") == Some(&json!(false)));
    let read = files(&window.shell);
    assert!(is_drawn, "the row is drawn");
    assert!(!has_rename, "the state has the menu of the branch of the server: {menu:?}");
    assert_eq!(field(&read, "/base/commit"), Some(json!(topic.trim())), "{read}");
    assert_eq!(field(&read, "/base/name"), Some(json!("origin/topic")));
}

/// Covers GITBRANCH-011: a right click on a row that is not the current branch opens its menu with Checkout, Rename and Delete available, and a branch of
/// Remotes has no Rename.
#[test]
fn branch_picker_when_a_row_is_right_clicked_should_show_its_menu() {
    // Arrange
    let repository = repository_with_remote();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);

    // Act
    right_click(&mut window, "git-branch-picker-row-0");
    let local_menu = branches(&window.shell);
    press(&mut window, "escape");
    press(&mut window, "ctrl-tab");
    right_click(&mut window, "git-branch-picker-row-0");
    let remote_menu = branches(&window.shell);

    // Assert
    assert_eq!(local_menu.get("isContextMenuOpen"), Some(&json!(true)));
    assert_eq!(menu_row(&local_menu, "Checkout").and_then(|row| row.get("isEnabled")), Some(&json!(true)));
    assert_eq!(menu_row(&local_menu, "Rename").and_then(|row| row.get("isEnabled")), Some(&json!(true)));
    assert_eq!(menu_row(&local_menu, "Delete").and_then(|row| row.get("isEnabled")), Some(&json!(true)));
    assert!(menu_row(&remote_menu, "Rename").is_none(), "a branch of Remotes has no Rename: {remote_menu}");
    assert!(menu_row(&remote_menu, "Checkout").is_some());
}

/// Covers GITBRANCH-040, GITBRANCH-041, GITBRANCH-042 and GITBRANCH-050: the New Branch button opens the dialog window, typing turns spaces into hyphens,
/// Create makes and checks out the branch and closes the dialog; Rename opens its window, takes a new name and renames the branch.
#[test]
fn branch_dialogs_when_used_should_create_and_rename_branches() {
    // Arrange
    let repository = repository_with_remote();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);

    // Act
    assert!(window.click("git-branch-picker-new-branch"), "New Branch is drawn");
    let mut new_dialog = dialog_window(&mut window).expect("the New Branch dialog opens");
    let new_fields = ["git-branch-name-box", "git-branch-base-box", "git-branch-checkout", "git-branch-create", "git-branch-cancel"]
        .map(|selector| new_dialog.debug_bounds(selector).is_some());
    new_dialog.simulate_input("my branch");
    new_dialog.run_until_parked();
    let typed = branch_dialog(&window.shell);
    let create_clicked = click_in(&mut new_dialog, "git-branch-create");
    finish_all(&mut window.shell);
    window.window.run_until_parked();
    let created_branch = repository.git(["branch", "--show-current"]).ok();
    let after_create = branch_dialog(&window.shell);

    // Rename through its dialog window.
    window.shell.run("git.rename-branch", &[("branch", "my-branch")]);
    let mut rename_dialog = dialog_window(&mut window).expect("the Rename Branch dialog opens");
    let rename_fields = ["git-branch-name-box", "git-branch-rename", "git-branch-cancel"].map(|selector| rename_dialog.debug_bounds(selector).is_some());
    let rename_state = branch_dialog(&window.shell);
    rename_dialog.simulate_keystrokes("ctrl-a");
    rename_dialog.simulate_input("trunk");
    rename_dialog.run_until_parked();
    let rename_clicked = click_in(&mut rename_dialog, "git-branch-rename");
    finish_all(&mut window.shell);
    window.window.run_until_parked();
    let final_branch = repository.git(["branch", "--show-current"]).ok();
    let after_rename = branch_dialog(&window.shell);

    // Assert
    assert_eq!(new_fields, [true; 5]);
    assert_eq!(typed.get("name"), Some(&json!("my-branch")), "spaces become hyphens while typing");
    assert!(create_clicked);
    assert_eq!(created_branch.as_deref(), Some("my-branch"));
    assert_eq!(after_create, Value::Null, "the dialog closes after Create");
    assert_eq!(rename_fields, [true; 3]);
    assert_eq!(rename_state.get("kind"), Some(&json!("rename")));
    assert_eq!(rename_state.get("branch"), Some(&json!("my-branch")));
    assert!(rename_clicked);
    assert_eq!(final_branch.as_deref(), Some("trunk"));
    assert_eq!(after_rename, Value::Null, "the dialog closes after Rename");
    assert_eq!(field(&window.shell.repository(), "/branch"), Some(json!("trunk")));
}

/// Covers GITBRANCH-005 and GITBRANCH-007: a list longer than the picker has a scroll bar, and opening the picker scrolls the current branch into view.
#[test]
fn branch_picker_when_the_list_is_long_should_have_a_scroll_bar_and_show_the_current_branch() {
    // Arrange
    let repository = TestRepository::new().expect("git works");
    repository.commit_file("a.txt", "a\n").expect("git works");
    for index in 0..30 {
        repository.git(["branch", &format!("branch-{index:02}")]).expect("git works");
    }
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);

    // Act
    open_picker(&mut window);
    for _ in 0..3 {
        window.window.run_until_parked();
    }
    let panel = window.bounds("git-branch-picker-panel").expect("the picker is drawn");
    let scroll_bar = window.bounds("git-branch-picker-scroll-bar");
    let current = window.bounds("git-branch-picker-row-30");
    let state = branches(&window.shell);

    // Assert
    assert_eq!(state.get("branchCount"), Some(&json!(31)));
    let bar = scroll_bar.expect("the scroll bar is drawn when the list is longer than the picker");
    assert_eq!(bar.size.width, px(17.0));
    assert_eq!(bar.right(), panel.right() - px(1.0), "it stands at the right edge of the picker: {bar:?}, {panel:?}");
    let current = current.expect("the current branch, the last in name order, is scrolled into view");
    assert!(current.top() >= panel.top() && current.bottom() <= panel.bottom(), "the current branch is in the picker: {current:?}, {panel:?}");
}

/// Covers GITBRANCH-010: the "..." button of the picker opens its one-row menu, whose row is Manage Branches and is red until stage 6.
#[test]
fn branch_picker_more_button_when_clicked_should_open_the_manage_branches_menu() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);

    // Act
    let clicked = window.click("git-branch-picker-more");
    window.window.run_until_parked();
    let menu_drawn = window.bounds("menu-0").is_some();
    let is_manage_implemented = window.shell.context.read(|app| {
        let command = rustide_user_interface::CommandDispatcher::command(app, rustide_commands::CommandId::new("git.manage-branches"));
        rustide_user_interface::CommandDispatcher::is_implemented(app, command.expect("the command is registered").id)
    });

    // Assert
    assert!(clicked);
    assert!(menu_drawn, "the menu is drawn");
    assert!(!is_manage_implemented, "Manage Branches comes in stage 6");
}

/// Covers GITBRANCH-040, GITBRANCH-041, GITBRANCH-042 and QUESTION-025: the "Based on:" list opens, filters and switches tabs, its rows become the base,
/// the check boxes change with the mouse and the keyboard, and Escape or Enter close the dialog.
#[test]
#[expect(clippy::too_many_lines, reason = "the test walks through the list, the boxes and the keys of the dialogs")]
fn branch_dialog_new_branch_when_its_list_boxes_and_keys_are_used_should_follow_them() {
    // Arrange
    let repository = repository_with_remote();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    open_picker(&mut window);
    assert!(window.click("git-branch-picker-new-branch"), "New Branch is drawn");
    let mut dialog = dialog_window(&mut window).expect("the New Branch dialog opens");

    // Act: the "Based on:" list opens and the filter box takes text.
    let base_clicked = click_in(&mut dialog, "git-branch-base-box");
    let after_base_click = branch_dialog(&window.shell);
    dialog.simulate_keystrokes("tab");
    dialog.run_until_parked();
    dialog.simulate_input("ma");
    dialog.run_until_parked();
    let while_filtered = branch_dialog(&window.shell);
    let filtered_rows = dialog.debug_bounds("git-branch-base-row-0").is_some();
    dialog.simulate_keystrokes("ctrl-a");
    dialog.simulate_keystrokes("backspace");
    dialog.run_until_parked();
    let cleared = branch_dialog(&window.shell);

    // Act: the Remotes tab and a row of it choose the base.
    let remotes_clicked = click_in(&mut dialog, "git-branch-base-tab-remotes");
    let on_remotes = branch_dialog(&window.shell);
    let remote_rows = [dialog.debug_bounds("git-branch-base-row-0").is_some(), dialog.debug_bounds("git-branch-base-row-1").is_some()];
    let row_clicked = click_in(&mut dialog, "git-branch-base-row-0");
    let after_row = branch_dialog(&window.shell);

    // Act: the mouse ticks the check boxes.
    let track_clicked = click_in(&mut dialog, "git-branch-track");
    let checkout_clicked = click_in(&mut dialog, "git-branch-checkout");
    let toggled = branch_dialog(&window.shell);

    // Act: Tab and Shift+Tab move the focus, and Escape closes without a branch.
    dialog.simulate_keystrokes("tab");
    dialog.simulate_keystrokes("shift-tab");
    dialog.run_until_parked();
    dialog.simulate_keystrokes("escape");
    dialog.run_until_parked();
    let after_escape = branch_dialog(&window.shell);

    // Act: a second dialog ticks "Checkout branch" with Tab and Space, then presses Create with Space.
    drop(window.shell.run("git.new-branch", &[]));
    window.window.run_until_parked();
    let mut second = dialog_window(&mut window).expect("the New Branch dialog opens again");
    second.simulate_input("second branch");
    second.simulate_keystrokes("tab tab");
    second.simulate_keystrokes("space");
    second.run_until_parked();
    let after_space = branch_dialog(&window.shell);
    second.simulate_keystrokes("tab");
    second.simulate_keystrokes("space");
    finish_all(&mut window.shell);
    window.window.run_until_parked();
    let after_confirm = branch_dialog(&window.shell);
    let created = repository.git(["branch", "--list", "second-branch"]).unwrap_or_default();

    // Act: a third dialog walks to Cancel with Tab, closes with Space, and Enter in the name box creates another branch.
    drop(window.shell.run("git.new-branch", &[]));
    window.window.run_until_parked();
    let mut third = dialog_window(&mut window).expect("the New Branch dialog opens a third time");
    third.simulate_keystrokes("tab tab tab tab");
    third.simulate_keystrokes("space");
    third.run_until_parked();
    let after_cancel = branch_dialog(&window.shell);

    drop(window.shell.run("git.new-branch", &[]));
    window.window.run_until_parked();
    let mut fourth = dialog_window(&mut window).expect("the New Branch dialog opens a fourth time");
    fourth.simulate_input("entered");
    fourth.simulate_keystrokes("enter");
    finish_all(&mut window.shell);
    window.window.run_until_parked();
    let entered = repository.git(["branch", "--list", "entered"]).unwrap_or_default();

    // Assert
    assert!(base_clicked && remotes_clicked && row_clicked, "base {base_clicked}, remotes {remotes_clicked}, row {row_clicked}");
    assert_eq!(after_base_click.get("baseList").and_then(|list| list.get("isOpen")), Some(&json!(true)), "{after_base_click}");
    assert_eq!(while_filtered.get("baseList").and_then(|list| list.get("filter")), Some(&json!("ma")), "{while_filtered}");
    assert!(filtered_rows, "the matching branch row is drawn");
    assert_eq!(cleared.get("baseList").and_then(|list| list.get("filter")), Some(&json!("")), "{cleared}");
    assert_eq!(on_remotes.get("baseList").and_then(|list| list.get("tab")), Some(&json!("remotes")), "{on_remotes}");
    assert_eq!(remote_rows, [true, true], "the remote branches are listed");
    assert_eq!(after_row.get("isBaseRemote"), Some(&json!(true)), "{after_row}");
    assert_eq!(after_row.get("basedOn").and_then(Value::as_str).map(|name| name.starts_with("origin/")), Some(true), "{after_row}");
    assert!(track_clicked && checkout_clicked);
    assert_eq!(toggled.get("isTrackChecked"), Some(&json!(true)), "{toggled}");
    assert_eq!(toggled.get("isCheckoutChecked"), Some(&json!(false)), "{toggled}");
    assert_eq!(after_escape, Value::Null, "Escape closes the dialog");
    assert_eq!(after_space.get("isCheckoutChecked"), Some(&json!(false)), "Space ticks the focused check box: {after_space}");
    assert_eq!(after_confirm, Value::Null, "Space on Create closes the dialog: {after_confirm}");
    assert_eq!(created.trim(), "second-branch", "the branch is created");
    assert_eq!(after_cancel, Value::Null, "Space on Cancel closes the dialog");
    assert_eq!(entered.split_whitespace().last(), Some("entered"), "Enter in the name box creates the branch");
}

/// Covers GITBRANCH-001 and GITBRANCH-003: opening the picker from the branch box draws it over the window and moves nothing of the layout.
#[test]
fn branch_box_when_the_picker_opens_should_keep_the_layout_where_it_was() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    let box_before = window.bounds("git-branch-box").expect("the branch box is drawn");
    let button_before = window.bounds("git-commit-button").expect("the commit button is drawn");
    let status_before = window.bounds("status-bar-message");

    // Act
    open_picker(&mut window);

    // Assert
    let box_after = window.bounds("git-branch-box").expect("the branch box stays drawn");
    let button_after = window.bounds("git-commit-button");
    let status_after = window.bounds("status-bar-message");
    let panel = window.bounds("git-branch-picker-panel").expect("the picker is drawn");
    assert_eq!(box_after, box_before, "the branch box stays where it was");
    assert_eq!(button_after, Some(button_before), "the commit button stays where it was");
    assert_eq!(status_after, status_before, "the status bar stays at the bottom of the window: {status_before:?} -> {status_after:?}");
    assert!((panel.top() - box_after.bottom()).abs() <= px(1.0), "the panel hangs from the branch box: {panel:?}, {box_after:?}");
}

/// Covers GITBRANCH-003: opening the picker from the status bar draws it above the bar and moves nothing of the layout.
#[test]
fn status_bar_when_the_picker_opens_should_keep_the_layout_where_it_was() {
    // Arrange
    let repository = repository_with_two_branches();
    let shell = shell_with_repository(&repository);
    let mut window = window_with_changes(shell);
    let box_before = window.bounds("git-branch-box").expect("the branch box is drawn");
    let status_before = window.bounds("status-bar-message").expect("the status bar is drawn");

    // Act
    drop(window.shell.run("git.show-branch-picker", &[]));
    finish_branch_reading(&mut window.shell);
    window.window.run_until_parked();

    // Assert
    let box_after = window.bounds("git-branch-box").expect("the branch box stays drawn");
    let status_after = window.bounds("status-bar-message");
    let panel = window.bounds("git-branch-picker-panel").expect("the picker is drawn");
    assert_eq!(box_after, box_before, "the branch box stays where it was");
    assert_eq!(status_after, Some(status_before), "the status bar stays at the bottom of the window: {status_before:?} -> {status_after:?}");
    assert!(panel.bottom() <= status_before.top(), "the panel opens above the status bar: {panel:?}, {status_before:?}");
}

/// Covers GITBRANCH-009, GITBRANCH-011 and CTXMENU-010: Shift+F10 and the menu key open the context menu below the row that the keys are on, also when the list
/// is scrolled, and so does a right click there. With other keys held none opens.
#[test]
fn branch_picker_menu_when_the_list_is_scrolled_should_stand_below_its_row() {
    // Arrange
    let repository = repository_with_two_branches();
    for number in 0..40 {
        repository.git(["branch", &format!("topic-{number:02}")]).expect("git works");
    }
    let mut window = window_with_changes(shell_with_repository(&repository));
    open_picker(&mut window);
    press(&mut window, "ctrl-shift-f10 alt-menu");
    let with_other_keys = branches(&window.shell).get("isContextMenuOpen").cloned();
    press(&mut window, &["down"; 60].join(" "));
    let last_row = "git-branch-picker-row-41";

    for key in [Some("shift-f10"), Some("menu"), None] {
        // Act
        if let Some(pressed) = key {
            press(&mut window, pressed);
        } else {
            right_click(&mut window, last_row);
        }

        // Assert
        assert_eq!(branches(&window.shell).get("isContextMenuOpen"), Some(&json!(true)), "case: {key:?}");
        let row = window.bounds(last_row).expect("the last row is in view");
        let menu = window.bounds("menu-0").expect("the menu is drawn");
        assert!((menu.top() - row.bottom()).abs() < px(3.0), "case: {key:?}: {menu:?} is not below {row:?}");
        press(&mut window, "escape");
    }
    assert_eq!(with_other_keys, Some(json!(false)));
}
