//! Integration tests for the window: typing, the keys, the mouse, the context menu, what is drawn, and scrolling (IMMEDIATE-001 to IMMEDIATE-003,
//! IMMEDIATE-006, IMMEDIATE-008, IMMEDIATE-009, IMMEDIATE-012, IMMEDIATE-014 and IMMEDIATE-026).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, VisualTestContext, point, px};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StatusMessage};
use serde_json::json;

use crate::immediate_shell::{ImmediateShell, evaluated, line};

/// Sets up a paused program and the main window with the sheet, which has the focus.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn opened() -> Result<(ImmediateShell, FakeDebuggedProgram, VisualTestContext), String> {
    let (mut shell, program) = ImmediateShell::paused()?;
    let window = shell.open_window();
    Ok((shell, program, window))
}

/// Returns where the element with the debug selector `name` is drawn, if it is.
fn drawn(window: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

/// Returns where the element with the debug selector `name` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
fn place_of(window: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
    drawn(window, name).unwrap_or_else(|| panic!("{name} is not drawn"))
}

/// Returns the place before the first character of the line at `index`.
fn start_of(window: &mut VisualTestContext, index: usize) -> Point<Pixels> {
    let text = place_of(window, &format!("immediate-line-text-{index}"));
    point(text.left() + px(1.0), text.center().y)
}

/// Runs 40 inputs with one line of answer each.
fn fill(shell: &ImmediateShell) {
    for _ in 0..40 {
        shell.enter("depth");
    }
}

/// Covers IMMEDIATE-001, IMMEDIATE-003 and IMMEDIATE-008: the window opens with the caret in it. What is typed goes to the last line, Enter runs it wherever
/// the caret is, and the next line is typed below the answer.
#[test]
fn window_when_it_is_opened_should_take_what_is_typed() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");

    // Act
    window.simulate_input("dept");
    window.simulate_input("h");
    let typed = shell.last_line();
    window.simulate_keystrokes("home enter");
    let has_answer = shell.wait_for_the_answer();
    window.simulate_input("na");

    // Assert
    assert_eq!((shell.sheet().get("isShown"), typed.as_str(), has_answer), (Some(&json!(true)), "depth", true));
    assert_eq!((shell.lines(), shell.last_line()), (vec![line("depth", "input"), line("4", "answer")], "na".to_owned()));
}

/// Covers IMMEDIATE-006 and IMMEDIATE-012: Up and Down go through the history while the caret is in the last line, and through the lines above it. Esc empties
/// the last line, but first gives up an evaluation.
#[test]
fn keys_when_the_caret_is_in_the_last_line_should_go_through_the_history() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    shell.enter("name");

    // Act
    let shown = ["up", "up", "down", "escape"].map(|key| {
        window.simulate_keystrokes(key);
        shell.last_line()
    });
    window.simulate_input("half");
    let above = start_of(&mut window, 2);
    window.simulate_click(above, Modifiers::none());
    window.simulate_keystrokes("up up");
    let after_moving = shell.last_line();
    shell.fake_adapter.hold_next_value("Slow()", "1");
    shell.begin_input("Slow()");
    shell.run("immediate.set-last-line", &[("text", "next")]);
    let after_escapes = [(); 2].map(|()| {
        window.simulate_keystrokes("escape");
        (shell.sheet().get("isEvaluating").cloned(), shell.last_line())
    });

    // Assert
    assert_eq!((shown, after_moving.as_str()), (["name", "depth", "name", ""].map(str::to_owned), "half"));
    assert_eq!(after_escapes, [(Some(json!(false)), "next".to_owned()), (Some(json!(false)), String::new())]);
}

/// Covers IMMEDIATE-008: typing on an earlier input copies it to the last line and goes on there at the same place; typing on an answer goes on at the end of
/// the last line. Nothing above the last line changes, also with Backspace and Delete.
#[test]
fn typing_when_the_caret_is_above_the_last_line_should_go_on_in_the_last_line() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    let before = shell.lines();
    window.simulate_input("half");
    let (input, answer) = (start_of(&mut window, 0), start_of(&mut window, 1));

    // Act
    window.simulate_click(input, Modifiers::none());
    window.simulate_keystrokes("backspace delete");
    let after_deleting = shell.last_line();
    window.simulate_click(answer, Modifiers::none());
    window.simulate_input("!");
    let on_answer = shell.last_line();
    window.simulate_click(input, Modifiers::none());
    window.simulate_keystrokes("end");
    window.simulate_input("+");
    window.simulate_input("1");
    let on_input = shell.last_line();

    // Assert
    assert_eq!([after_deleting, on_answer, on_input], ["half", "half!", "depth+1"]);
    assert_eq!(shell.lines(), before);
}

/// Covers IMMEDIATE-008: in the last line text is deleted before and behind the caret, by characters and by words, and what is selected is replaced.
#[test]
fn deleting_when_the_caret_is_in_the_last_line_should_change_it() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    let cases = [
        ("backspace", "alpha.bet"),
        ("ctrl-backspace", "alpha."),
        ("home delete", "lpha.beta"),
        ("home ctrl-delete", ".beta"),
        ("home backspace", "alpha.beta"),
        ("delete", "alpha.beta"),
        ("shift-left shift-left backspace", "alpha.be"),
        ("shift-home delete", ""),
    ];

    for (keys, expected) in cases {
        shell.run("immediate.set-last-line", &[("text", "alpha.beta")]);

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(shell.last_line(), expected, "{keys}");
    }
    shell.run("immediate.set-last-line", &[("text", "alpha.beta")]);
    window.simulate_keystrokes("shift-left shift-left");
    window.simulate_input("g");
    window.simulate_input("x");
    assert_eq!(shell.last_line(), "alpha.begx");
}

/// Covers IMMEDIATE-008: of a selection that begins above the last line only the part in the last line is replaced, by typing, Backspace and Cut.
#[test]
fn typing_when_the_selection_begins_above_the_last_line_should_replace_its_part_there() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    let before = shell.lines();
    for (keys, expected) in [("g", "geta"), ("backspace", "eta"), ("ctrl-x", "eta")] {
        shell.run("immediate.set-last-line", &[("text", "beta")]);
        let (answer, last) = (start_of(&mut window, 1), start_of(&mut window, 2));

        // Act
        window.simulate_click(answer, Modifiers::none());
        window.simulate_click(last, Modifiers::shift());
        window.simulate_keystrokes("shift-right");
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!((shell.last_line().as_str(), shell.lines()), (expected, before.clone()), "{keys}");
    }
    assert_eq!(shell.clipboard(), "b");
}

/// Covers IMMEDIATE-009 and IMMEDIATE-020: the clipboard keys and Ctrl+A act on the sheet while it has the focus, and a drag selects above the last line.
#[test]
fn clipboard_keys_when_the_window_has_the_focus_should_act_on_the_sheet() {
    // Arrange
    let (shell, program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    window.simulate_input("name");

    // Act
    window.simulate_keystrokes("ctrl-a ctrl-c");
    let copied_all = shell.clipboard();
    let (from, to) = (start_of(&mut window, 0), start_of(&mut window, 1));
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    window.simulate_keystrokes("ctrl-c");
    let copied_drag = shell.clipboard();
    window.simulate_keystrokes("ctrl-end shift-home ctrl-x");
    let cut = (shell.clipboard(), shell.last_line());
    window.simulate_keystrokes("ctrl-v ctrl-v");

    // Assert
    assert_eq!((copied_all.as_str(), copied_drag.as_str()), ("depth\n4\nname", "depth\n"));
    assert_eq!((cut, shell.last_line()), (("name".to_owned(), String::new()), "namename".to_owned()));
    assert_eq!(evaluated(&program), ["depth"]);
}

/// Covers IMMEDIATE-008: a second click selects the word and a third one the line, as in the editor.
#[test]
fn clicks_when_they_follow_each_other_should_select_the_word_and_the_line() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    window.simulate_input("alpha.beta");
    let position = start_of(&mut window, 0);

    // Act
    let selected = [2, 3].map(|click_count| {
        window.simulate_event(gpui::MouseDownEvent { button: MouseButton::Left, position, modifiers: Modifiers::none(), click_count, first_mouse: false });
        window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        shell.run("immediate.copy", &[]);
        shell.clipboard()
    });

    // Assert
    assert_eq!(selected, ["alpha", "alpha.beta"]);
}

/// Covers IMMEDIATE-009: the context menu opens with a right-click and with its keys, keeps what is selected, runs its commands, and closes.
#[test]
fn context_menu_when_it_is_asked_for_should_open() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    window.simulate_keystrokes("ctrl-a");
    let place = start_of(&mut window, 0);
    let is_open = |asked: &ImmediateShell| asked.sheet().get("isContextMenuOpen") == Some(&json!(true));

    // Act
    window.simulate_mouse_down(place, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(place, MouseButton::Right, Modifiers::none());
    let (after_click, can_copy) = (is_open(&shell), shell.is_enabled("immediate.copy"));
    window.simulate_keystrokes("escape");
    let after_escape = is_open(&shell);
    window.simulate_keystrokes("shift-f10");
    let after_key = is_open(&shell);
    window.simulate_keystrokes("down down down enter");

    // Assert
    assert_eq!((after_click, can_copy, after_escape, after_key), (true, true, false, true));
    assert!(!is_open(&shell), "the menu is still open");
}

/// Covers IMMEDIATE-002 and the measurements: the lines stand below each other without a gap, all begin at the same place at the left edge, in rows of the same
/// height, and the caret is in the last one.
#[test]
fn window_when_it_is_drawn_should_have_the_lines_below_each_other() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    window.run_until_parked();

    // Act
    let rows = [0, 1, 2].map(|index| place_of(&mut window, &format!("immediate-line-{index}")));
    let texts = [0, 1].map(|index| place_of(&mut window, &format!("immediate-line-text-{index}")));
    let (area, caret) = (place_of(&mut window, "immediate-text"), place_of(&mut window, "immediate-caret"));

    // Assert
    let [first, second, last] = rows;
    assert_eq!((first.top(), second.top(), last.top()), (area.top(), first.bottom(), second.bottom()));
    assert!(texts.iter().all(|text| text.left() > area.left() && text.left() == caret.left()), "{texts:?} {caret:?}");
    assert_eq!((caret.top(), caret.bottom()), (last.top(), last.bottom()));
}

/// Covers IMMEDIATE-026: the remark stands behind an agent's input and nowhere else, is no part of the text, and an agent's input that a person goes on with is
/// the person's own.
#[test]
fn window_when_an_input_is_of_an_agent_should_say_so_behind_it() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("name");
    let arguments = CommandArguments::default().with("text", "depth");
    let permissions = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name].into_iter().collect();

    // Act
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, |agent_app| {
            CommandDispatcher::run(CommandId::new("debug.evaluate-immediate"), &arguments, agent_app)
        })
    });
    let has_answer = shell.wait_for_the_answer();
    window.run_until_parked();
    let remarks = [0, 1, 2, 3, 4].map(|index| drawn(&mut window, &format!("immediate-remark-{index}")));
    let text = place_of(&mut window, "immediate-line-text-2");
    window.simulate_keystrokes("ctrl-a ctrl-c");
    let position = start_of(&mut window, 2);
    window.simulate_click(position, Modifiers::none());
    window.simulate_keystrokes("end");
    window.simulate_input(" ");
    let copied_up = shell.last_line();
    window.simulate_keystrokes("enter");
    let is_answered = shell.wait_for_the_answer();
    window.run_until_parked();

    // Assert
    assert_eq!((outcome, has_answer, is_answered), (CommandOutcome::Started { operation: 2 }, true, true));
    assert!(matches!(remarks, [None, None, Some(remark), None, None] if remark.left() > text.right()), "{remarks:?} {text:?}");
    assert_eq!((shell.clipboard().as_str(), copied_up.as_str()), ("name\n\"Tamsel\"\ndepth\n4\n", "depth "));
    assert!(drawn(&mut window, "immediate-remark-4").is_none(), "the person's own input has the remark");
}

/// Covers IMMEDIATE-003 and IMMEDIATE-014: only the lines in view are drawn. The last one stays in view after Enter and when an answer comes, and what somebody
/// has scrolled to stays where it is.
#[test]
fn window_when_there_are_many_lines_should_keep_the_last_line_in_view() {
    // Arrange
    let (shell, program, mut window) = opened().expect("the program pauses");
    fill(&shell);
    window.run_until_parked();
    let is_drawn = |shown: &mut VisualTestContext, index: usize| drawn(shown, &format!("immediate-line-{index}")).is_some();
    let after_running = [0, 79, 80].map(|index| is_drawn(&mut window, index));

    // Act
    shell.fake_adapter.hold_next_value("Slow()", "1");
    shell.begin_input("Slow()");
    window.simulate_input("next");
    window.simulate_keystrokes("left");
    program.answer_late();
    let is_answered = shell.wait_for_the_answer();
    window.run_until_parked();
    let after_answer = [0, 82].map(|index| is_drawn(&mut window, index));
    let position = place_of(&mut window, "immediate-text").center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Lines(point(0.0, 500.0)), ..ScrollEvent::default() });
    let after_scrolling = [0, 82].map(|index| is_drawn(&mut window, index));
    shell.run("debug.evaluate-immediate", &[("text", "depth")]);
    let is_answered_again = shell.wait_for_the_answer();
    window.run_until_parked();
    let after_another = [0, 84].map(|index| is_drawn(&mut window, index));

    // Assert
    assert_eq!((after_running, is_answered, is_answered_again), ([false, true, true], true, true));
    assert_eq!((after_answer, after_scrolling, after_another), ([false, true], [true, false], [true, false]));
}

/// Covers IMMEDIATE-002 (no word wrap): the scroll bars scroll by a press beside the thumb and by dragging it, down and along long lines.
#[test]
fn scroll_bars_when_they_are_used_should_scroll_the_sheet() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    fill(&shell);
    shell.run("immediate.set-last-line", &[("text", &"x".repeat(2_000))]);
    window.simulate_keystrokes("ctrl-home");
    let thumbs = |shown: &mut VisualTestContext| ["immediate-vertical-thumb", "immediate-horizontal-thumb"].map(|name| place_of(shown, name));
    let before = thumbs(&mut window);

    // Act
    let (down, right) = (place_of(&mut window, "immediate-vertical-arrow-down"), place_of(&mut window, "immediate-horizontal-arrow-right"));
    for beside in [point(down.center().x, down.top() - px(3.0)), point(right.left() - px(3.0), right.center().y)] {
        window.simulate_click(beside, Modifiers::none());
    }
    let after_presses = thumbs(&mut window);
    for thumb in after_presses {
        let to = point(px(0.0), px(0.0));
        window.simulate_mouse_down(thumb.center(), MouseButton::Left, Modifiers::none());
        window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    }
    let after_drags = thumbs(&mut window);

    // Assert
    assert!(after_presses[0].top() > before[0].top() && after_presses[1].left() > before[1].left(), "{before:?} {after_presses:?}");
    assert_eq!(after_drags, before);
}

/// Covers IMMEDIATE-022: what an input method or a keyboard types is refused like any other text that cannot be seen, and the line stays.
#[test]
fn typing_when_the_text_is_hostile_should_leave_the_line() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    window.simulate_input("half");

    // Act
    window.simulate_input("\u{202e}");
    let reason = shell.context.read(StatusMessage::text);
    let refused = shell.refusal("immediate.set-last-line", &[("text", "\u{202e}")]);

    // Assert
    assert_eq!((shell.last_line().as_str(), reason.as_str()), ("half", refused.as_str()));
    assert!(!refused.is_empty(), "no reason");
}

/// Covers IMMEDIATE-008: a selection that reaches from the last line up into an earlier input begins above the last line too, whichever end the caret is at.
/// Typing replaces the part of it that is in the last line, and what stands behind that part stays.
#[test]
fn typing_when_the_selection_was_made_upwards_should_replace_its_part_in_the_last_line() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    let before = shell.lines();
    shell.run("immediate.set-last-line", &[("text", "beta")]);
    let input = start_of(&mut window, 0);

    // Act
    window.simulate_keystrokes("home right");
    window.simulate_click(input, Modifiers::shift());
    window.simulate_input("g");

    // Assert
    assert_eq!((shell.last_line().as_str(), shell.lines()), ("geta", before));
}

/// Covers IMMEDIATE-009 and IMMEDIATE-028: Clear All, by a person or by an agent, leaves the last line with the caret where it is, so that typing goes on
/// there.
#[test]
fn clear_when_the_caret_is_inside_the_last_line_should_leave_it_there() {
    // Arrange
    let (shell, _program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    window.simulate_input("beta");
    window.simulate_keystrokes("left left");

    // Act
    shell.run("immediate.clear", &[]);
    window.simulate_input("x");

    // Assert
    assert_eq!((shell.last_line().as_str(), shell.lines()), ("bexta", Vec::new()));
}

/// Covers IMMEDIATE-039: the caret is on an input that has run, and several lines are pasted. They are run, and the input that has run already is not run
/// again.
#[test]
fn paste_when_the_caret_is_on_an_earlier_input_should_not_run_that_again() {
    // Arrange
    let (shell, program, mut window) = opened().expect("the program pauses");
    shell.enter("depth");
    let input = start_of(&mut window, 0);
    window.simulate_click(input, Modifiers::none());
    window.simulate_keystrokes("end");
    shell.set_clipboard("\nname\nname\n");

    // Act
    window.simulate_keystrokes("ctrl-v");
    let is_over = shell.wait_for_the_answer();

    // Assert
    assert_eq!((is_over, evaluated(&program)), (true, ["depth", "name", "name"].map(str::to_owned).to_vec()));
}

/// Covers IMMEDIATE-009 and CTXMENU-010: a key for the context menu scrolls the caret into view before the menu opens below it.
#[test]
fn context_menu_when_the_caret_is_out_of_view_should_scroll_to_it_first() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let (shell, _program, mut window) = opened().expect("the program pauses");
        fill(&shell);
        window.simulate_keystrokes("ctrl-home");
        window.simulate_keystrokes(&["ctrl-down"; 30].join(" "));
        window.run_until_parked();
        let before = drawn(&mut window, "immediate-line-0");

        // Act
        window.simulate_keystrokes(key);
        window.run_until_parked();

        // Assert
        let area = place_of(&mut window, "immediate-text");
        assert!(before.is_none_or(|row| row.bottom() <= area.top()), "case: {key}: the line was in view: {before:?}");
        assert_eq!(shell.sheet().get("isContextMenuOpen"), Some(&json!(true)), "case: {key}");
        let (row, menu) = (place_of(&mut window, "immediate-line-0"), place_of(&mut window, "menu-0"));
        assert_eq!(row.top(), area.top(), "case: {key}");
        assert!((menu.top() - row.bottom()).abs() < px(2.0), "case: {key}: {menu:?} is not below {row:?}");
    }
}
