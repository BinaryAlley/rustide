//! Integration tests for what the merge editor draws and for the pointer and the keys in it (MERGEEDITOR-010 to MERGEEDITOR-054).

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point, px};
use rustide_commands::CommandOutcome;
use rustide_git::{ConflictKind, IndexStage, OngoingOperationKind};
use rustide_user_interface::UndoDirection;
use serde_json::{Value, json};

use crate::{
    changes_window::{ChangesWindow, modified},
    merge_editor::{COMMON, decided, merging, open, result_text, run, state, take_step, type_at, window_with},
};

/// Returns the button of `command` in the toolbar as the state tells it.
fn button(changes: &ChangesWindow, command: &str) -> Value {
    let told = state(changes);
    let buttons = told.get("toolbar").and_then(Value::as_array).cloned().unwrap_or_default();
    buttons.into_iter().find(|button| button["command"] == json!(command)).unwrap_or_default()
}

/// Covers MERGEEDITOR-010, MERGEEDITOR-020, MERGEEDITOR-021 and MERGEEDITOR-030: the parts are drawn from top to bottom, and a block has a box only on the
/// sides that changed it.
#[test]
fn merge_editor_when_it_opens_should_draw_its_parts_and_the_boxes() {
    // Arrange
    let mut changes = merging().expect("the window opens");

    // Act
    let tops = ["merge-toolbar", "merge-counts", "merge-incoming", "merge-result"].map(|part| changes.bounds(part).top());
    let boxes = ["merge-box-incoming-1", "merge-box-current-1", "merge-box-current-2", "merge-box-incoming-3"].map(|name| changes.is_drawn(name));
    let missing = ["merge-box-incoming-2", "merge-box-current-3", "merge-box-incoming-1-bracket"].map(|name| changes.is_drawn(name));

    // Assert
    assert!(tops.is_sorted(), "from top to bottom: {tops:?}");
    let (incoming, current) = (changes.bounds("merge-incoming"), changes.bounds("merge-current"));
    assert!(incoming.right() <= current.left(), "the upper texts are side by side: {incoming:?}, {current:?}");
    assert_eq!(boxes, [true; 4]);
    assert_eq!(missing, [false; 3], "no box for a side that changed nothing, and no bracket over one row");
}

/// Covers MERGEEDITOR-054 and MERGEEDITOR-075: only what is in view is drawn, and the upper texts follow the result to a block far below.
#[test]
fn next_difference_when_the_block_is_far_below_should_scroll_all_texts_to_it() {
    // Arrange
    let mut changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");
    let text = |name: &str| {
        let lines = (0..2_000).map(|line| if line == 3 || line == 1_900 { format!("{name} {line}\n") } else { format!("line {line}\n") });
        lines.collect::<String>()
    };
    for (stage, name) in [(IndexStage::Common, "common"), (IndexStage::Ours, "ours"), (IndexStage::Theirs, "theirs")] {
        changes.git.shell.reader.answer_committed_file(stage.name(), "clash.txt", Some(&text(name)));
    }
    open(&mut changes);
    let names = ["merge-box-incoming-1", "merge-box-current-1", "merge-box-incoming-2", "merge-box-current-2"];
    let before = names.map(|name| changes.is_drawn(name));

    // Act
    run(&mut changes, "git.merge-next-difference", &[]);
    let after = names.map(|name| changes.is_drawn(name));

    // Assert
    assert_eq!(before, [true, true, false, false]);
    assert_eq!(after, [false, false, true, true]);
    assert_eq!(changes.bounds("merge-box-incoming-2").top(), changes.bounds("merge-box-current-2").top());
}

/// Covers MERGEEDITOR-026 and MERGEEDITOR-030: with both sides taken, the boxes of a block are level and have brackets over all of its rows.
#[test]
fn take_when_both_sides_are_taken_should_keep_the_boxes_level() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    run(&mut changes, "git.merge-take-incoming", &[]);
    run(&mut changes, "git.merge-take-current", &[]);

    // Act
    let [incoming, current] = ["merge-box-incoming-1", "merge-box-current-1"].map(|name| changes.bounds(name).center().y);
    let bracket = changes.bounds("merge-box-incoming-1-bracket");

    // Assert
    assert_eq!(incoming, current, "MERGEEDITOR-026: the room keeps both sides level");
    assert!(bracket.top() < incoming && bracket.bottom() > incoming, "MERGEEDITOR-030: the bracket is over the room too");
}

/// Covers MERGEEDITOR-030, MERGEEDITOR-031 and MERGEEDITOR-038: a click on a box takes the side and moves the caret to the block.
#[test]
fn click_when_on_the_box_of_a_block_should_take_the_side() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    run(&mut changes, "git.merge-next-difference", &[]);
    let before = changes.is_drawn("merge-box-current-1-check");

    // Act
    changes.click("merge-box-current-1");

    // Assert
    assert_eq!(decided(&changes, 1), (json!(["current"]), json!(false)));
    assert_eq!(state(&changes)["currentBlock"], json!(1));
    assert!(!before && changes.is_drawn("merge-box-current-1-check"), "the box is ticked");
}

/// Covers MERGEEDITOR-037: a click on the box in a heading takes every conflict from its side.
#[test]
fn click_when_on_the_box_of_a_heading_should_take_all_conflicts() {
    // Arrange
    let mut changes = merging().expect("the window opens");

    // Act
    changes.click("merge-box-all-incoming");

    // Assert
    assert_eq!(state(&changes)["takesAllIncoming"], json!("all"));
    assert!(changes.is_drawn("merge-box-all-incoming-check"));
    assert!(!changes.is_drawn("merge-box-all-current-check"));
}

/// Covers MERGEEDITOR-036: "Take Incoming" and "Take Current" look switched on for a side that is taken, and are off for one without a box.
#[test]
fn toolbar_when_the_caret_goes_from_block_to_block_should_follow_it() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let looks = |window: &ChangesWindow| {
        ["git.merge-take-incoming", "git.merge-take-current"].map(|id| (button(window, id)["isEnabled"].clone(), button(window, id)["isChecked"].clone()))
    };

    // Act
    let at_conflict = looks(&changes);
    run(&mut changes, "git.merge-next-difference", &[]);
    let at_current = looks(&changes);

    // Assert
    assert_eq!(at_conflict, [(json!(true), json!(false)), (json!(true), json!(false))]);
    assert_eq!(at_current, [(json!(false), json!(false)), (json!(true), json!(true))]);
}

/// Covers MERGEEDITOR-053: with only conflicts shown, merged blocks have no boxes and are not gone to. No text goes.
#[test]
fn show_conflicts_only_when_switched_should_take_the_boxes_of_merged_blocks_away() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let before = result_text(&changes);
    let looks = |window: &mut ChangesWindow| {
        let boxes = [window.is_drawn("merge-box-incoming-1"), window.is_drawn("merge-box-current-2")];
        (boxes, window.git.shell.is_enabled("git.merge-next-difference"), window.git.shell.is_enabled("git.merge-next-conflict"))
    };

    // Act
    let outcome = run(&mut changes, "git.merge-show-conflicts-only", &[]);
    let on = looks(&mut changes);
    run(&mut changes, "git.merge-show-conflicts-only", &[]);
    let off = looks(&mut changes);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(on, ([true, false], false, true));
    assert_eq!(off, ([true, true], true, true));
    assert_eq!(result_text(&changes), before);
}

/// Covers MERGEEDITOR-024 and MERGEEDITOR-081: the switch for changed words is on at first.
#[test]
fn show_word_differences_when_run_should_switch_it_off_and_on() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let mut seen = vec![state(&changes)["showsWordDifferences"].clone()];

    // Act
    for _ in 0..2 {
        run(&mut changes, "git.merge-show-word-differences", &[]);
        seen.push(state(&changes)["showsWordDifferences"].clone());
    }

    // Assert
    assert_eq!(seen, [json!(true), json!(false), json!(true)]);
    assert_eq!(button(&changes, "git.merge-show-word-differences")["isChecked"], json!(true));
}

/// Covers MERGEEDITOR-014: the layouts put the parts beside or below each other, and what was decided stays.
#[test]
fn layouts_when_chosen_should_arrange_the_parts() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    run(&mut changes, "git.merge-take-incoming", &[]);

    for (command, name) in [("git.merge-vertical-view", "vertical"), ("git.merge-horizontal-view", "horizontal"), ("git.merge-mixed-view", "mixed")] {
        // Act
        let outcome = run(&mut changes, command, &[]);
        let [incoming, result, current] = ["merge-incoming", "merge-result", "merge-current"].map(|part| changes.bounds(part));
        let incoming_box = changes.bounds("merge-box-incoming-1");

        // Assert
        assert_eq!((outcome, &state(&changes)["layout"]), (CommandOutcome::Completed, &json!(name)));
        let is_as_said = match name {
            "vertical" => incoming.right() <= result.left() && result.right() <= current.left() && incoming_box.center().x > incoming.center().x,
            "horizontal" => incoming.bottom() <= result.top() && result.bottom() <= current.top() && incoming_box.center().x < incoming.center().x,
            _ => incoming.right() <= current.left() && incoming.bottom() <= result.top(),
        };
        assert!(is_as_said, "{name}: {incoming:?}, {result:?}, {current:?}, {incoming_box:?}");
        assert_eq!(decided(&changes, 1), (json!(["incoming"]), json!(false)), "{name}");
    }
}

/// Covers MERGEEDITOR-015: a splitter follows the pointer, and a double click puts it back.
#[test]
fn splitter_when_dragged_and_clicked_twice_should_move_and_go_back() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let first = |window: &ChangesWindow| state(window)["splitters"]["first"].as_f64().unwrap_or_default();
    let before = first(&changes);
    let from = changes.bounds("merge-splitter-first").center();
    let to = point(from.x - px(120.0), from.y);
    let modifiers = Modifiers::none();

    // Act
    let window = &mut changes.git.window;
    window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: from, modifiers, click_count: 1, first_mouse: false });
    window.run_until_parked();
    window.simulate_mouse_move(to, MouseButton::Left, modifiers);
    window.simulate_event(MouseUpEvent { button: MouseButton::Left, position: to, modifiers, click_count: 1 });
    window.run_until_parked();
    let dragged = first(&changes);
    changes.double_click("merge-splitter-first");
    let after = first(&changes);

    // Assert
    assert!(dragged < before, "it went to the left: {before}, {dragged}");
    assert!((after - before).abs() < 1e-6, "it is back: {before}, {after}");
}

/// Covers MERGEEDITOR-015 and MERGEEDITOR-080: the command moves the splitter that is named, and says what is wrong otherwise.
#[test]
fn move_splitter_when_the_arguments_are_wrong_should_refuse() {
    for (splitter, share, is_done) in [("second", "0.3", true), ("third", "0.3", false), ("first", "wide", false)] {
        // Arrange
        let mut changes = merging().expect("the window opens");
        let before = state(&changes)["splitters"].clone();

        // Act
        let outcome = run(&mut changes, "git.merge-move-splitter", &[("splitter", splitter), ("share", share)]);

        // Assert
        assert_eq!(outcome == CommandOutcome::Completed, is_done, "{splitter} {share}: {outcome:?}");
        assert_eq!(state(&changes)["splitters"] != before, is_done, "{splitter} {share}");
    }
}

/// Covers MERGEEDITOR-020: the gear and "Compare" open their menus, with a mark at the present layout.
#[test]
fn menus_when_asked_for_should_open() {
    for command in ["git.merge-show-options", "git.merge-show-comparisons"] {
        // Arrange
        let mut changes = merging().expect("the window opens");
        let before = changes.is_drawn("menu-0");

        // Act
        let outcome = run(&mut changes, command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(!before && changes.is_drawn("menu-0"), "{command}");
    }
    let changes = merging().expect("the window opens");
    let rows = button(&changes, "git.merge-show-options")["dropDown"]["rows"].as_array().cloned().unwrap_or_default();
    let marked: Vec<&Value> = rows.iter().filter(|row| row["isChecked"] == json!(true)).map(|row| &row["label"]).collect();
    assert_eq!(marked, [&json!("Mixed View")]);
}

/// Covers MERGEEDITOR-020, MERGEEDITOR-036 and MERGEEDITOR-050: the keys of the merge editor work in each of its texts.
#[test]
fn keys_when_a_text_has_the_focus_should_run_the_commands_of_the_merge_editor() {
    for (focus, part) in [("alt-1", "incoming"), ("alt-2", "result"), ("alt-3", "current")] {
        // Arrange
        let mut changes = merging().expect("the window opens");
        run(&mut changes, "git.merge-focus-result", &[]);

        // Act
        changes.press(focus);
        let focused = state(&changes)["focusedPart"].clone();
        let mut places = Vec::new();
        for key in ["f8", "f8", "shift-f8", "shift-f9"] {
            changes.press(key);
            places.push(state(&changes)["currentBlock"].clone());
        }
        changes.press("f10");
        changes.press("f11");

        // Assert
        assert_eq!(focused, json!(part), "{focus}");
        assert_eq!(places, [json!(2), json!(3), json!(2), json!(1)], "{focus}");
        assert_eq!(decided(&changes, 1), (json!(["incoming", "current"]), json!(false)), "{focus}");
    }
}

/// Covers MERGEEDITOR-026, MERGEEDITOR-042 and MERGEEDITOR-054: what is written between blocks pushes the blocks below it down in all three texts.
#[test]
fn typing_when_lines_are_added_between_blocks_should_move_the_boxes_in_the_upper_texts() {
    // Arrange
    let mut changes = merging().expect("the window opens");
    let before = [changes.bounds("merge-box-incoming-3").top(), changes.bounds("merge-box-current-2").top()];

    // Act
    let typed = type_at(&mut changes, "one\ntwo\nthree\n".len(), "new\nlines\n");
    let after = [changes.bounds("merge-box-incoming-3").top(), changes.bounds("merge-box-current-2").top()];
    let undone = take_step(&mut changes, UndoDirection::Undo);
    let back = [changes.bounds("merge-box-incoming-3").top(), changes.bounds("merge-box-current-2").top()];

    // Assert
    assert_eq!((typed, undone), (Ok(()), Ok(())));
    assert!(after[0] > before[0] && after[1] > before[1], "{before:?}, {after:?}");
    assert_eq!(after[0] - before[0], after[1] - before[1], "both by the same rows");
    assert_eq!(back, before);
}

/// Covers MERGEEDITOR-067: a tab in which nothing is decided, or everything is undone, closes by itself when the conflict has ended elsewhere.
#[test]
fn merge_editor_when_the_conflict_ends_elsewhere_and_nothing_is_decided_should_close() {
    for is_undone in [false, true] {
        // Arrange
        let mut changes = merging().expect("the window opens");
        if is_undone {
            run(&mut changes, "git.merge-take-incoming", &[]);
            take_step(&mut changes, UndoDirection::Undo).expect("the click can be undone");
        }

        // Act
        let answered = changes.read_again(vec![modified("clash.txt")]);
        changes.git.window.run_until_parked();

        // Assert
        assert_eq!(answered, Ok(()));
        assert_eq!(state(&changes), Value::Null, "undone: {is_undone}");
        assert!(changes.git.shell.open_paths().is_empty(), "undone: {is_undone}");
        let question = changes.git.state("shell.question");
        assert!(question.get("kind").is_none_or(Value::is_null), "undone: {is_undone}: nothing is asked: {question}");
    }
}

/// Covers MERGEEDITOR-080: the commands of the looks do nothing without a merge editor.
#[test]
fn looks_when_no_merge_editor_is_active_should_be_disabled() {
    // Arrange
    let changes = window_with(OngoingOperationKind::Merge, ConflictKind::BothModified, Some(COMMON)).expect("the window opens");

    for command in ["git.merge-show-conflicts-only", "git.merge-vertical-view", "git.merge-move-splitter", "git.merge-show-options"] {
        // Act
        let is_enabled = changes.git.shell.is_enabled(command);

        // Assert
        assert!(!is_enabled, "{command}");
    }
}
