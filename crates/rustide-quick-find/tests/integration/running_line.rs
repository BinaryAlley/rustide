//! Integration tests for the line along the bottom edge of the box while something runs that was started in it (QUICKFIND-050). What the tests had to settle
//! are the debug selectors below.

use std::{rc::Rc, time::Duration};

use gpui::{Bounds, Pixels, Window, px};
use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, FileSearchOutcome, FileSearches};
use serde_json::Value;

use crate::{
    find_box::{BOX, FOCUS_LINE, bounds_of, is_drawn, window},
    quick_find_shell::{CLOSE, FIND_ALL, FIND_NEXT, QUICK_FIND, QuickFindShell, SET_CHOICE},
    replace_shell::{REPLACE_ALL, ready_to_replace},
};

/// The line while something runs.
const LINE: &str = "quick-find-progress";

/// The part of it that moves.
const PART: &str = "quick-find-progress-part";

/// Longer than a moment.
const LONGER: Duration = Duration::from_secs(1);

/// The number of the operation that the stand-ins for the commands of Find in Files start.
const OPERATION: u64 = 7;

/// What those commands take.
const PARAMETERS: [&str; 11] =
    ["text", "newText", "preserveCase", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn", "isApart", "moveFocus", "goesInRounds", "startAt"];

/// Returns a shell whose box looks for "cart" in all open documents, with the row for Replace. The commands of Find in Files start the operation
/// [`OPERATION`], which runs until [`end_operation`].
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened_in_files() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    for id in ["find-in-files.find-all", "find-in-files.find-next", "find-in-files.replace-all"] {
        let parameters = PARAMETERS.map(|name| CommandParameter { name, description: "", kind: ParameterKind::Text, is_required: false }).to_vec();
        let command = Command::new(CommandId::new(id), id).with_parameters(Vec::leak(parameters));
        shell.context.update(|app| CommandDispatcher::register_starting(app, command, Rc::new(|_, _| Ok(OPERATION)))).map_err(|error| error.to_string())?;
    }
    shell.open("Shop.txt", "cart one\n")?;
    shell.run(QUICK_FIND, &[]);
    for (choice, value) in [("text", "cart"), ("isReplaceShown", "true"), ("newText", "bag"), ("place", "all-open-documents")] {
        shell.choose(choice, value);
    }
    Ok(shell)
}

/// Ends the operation [`OPERATION`] with one match.
fn end_operation(shell: &QuickFindShell) {
    shell.context.update(|app| FileSearches::report(app, OPERATION, FileSearchOutcome::Listed(1)));
    shell.settle();
}

/// Lets everything that runs go on step by step, with time passing between the first steps as when the computer is busy, and returns whether the line was there
/// at any of them.
fn comes_while_time_passes(shell: &mut QuickFindShell) -> bool {
    let end = shell.context.executor().now() + LONGER;
    let mut has_come = false;
    loop {
        if shell.context.executor().now() < end {
            shell.context.dispatcher.advance_clock_to_next_timer();
        }
        if !shell.context.executor().tick() {
            return has_come;
        }
        has_come |= has_line(shell) == [true; 2];
    }
}

/// Returns whether the line is there as the window draws it, and as the state says.
fn has_line(shell: &mut QuickFindShell) -> [bool; 2] {
    [is_drawn(shell, LINE), shell.active_box().get("hasMovingLine") == Some(&Value::Bool(true))]
}

/// Covers QUICKFIND-050: whatever runs in files for the box, the line moves after a moment and until the end, with the focus or without it, in the place of the
/// line for the focus.
#[test]
fn line_when_something_runs_in_files_should_move_after_a_moment_until_the_end() {
    for command in [FIND_NEXT, FIND_ALL, REPLACE_ALL] {
        // Arrange
        let mut shell = opened_in_files().expect("the box opens");
        let (whole, focus_line) = (bounds_of(&mut shell, BOX), bounds_of(&mut shell, FOCUS_LINE));

        // Act
        shell.start(command, &[]);
        shell.context.run_until_parked();
        let at_once = has_line(&mut shell);
        shell.context.executor().advance_clock(LONGER);
        shell.context.run_until_parked();

        // Assert
        assert_eq!((at_once, has_line(&mut shell)), ([false; 2], [true; 2]), "{command}");
        let [line, part] = [LINE, PART].map(|place| bounds_of(&mut shell, place));
        assert_eq!((line, bounds_of(&mut shell, BOX), is_drawn(&mut shell, FOCUS_LINE)), (focus_line, whole, false), "{command}");
        assert!(part.size.width > px(0.0) && part.size.width < line.size.width / 2.0, "{command}: {part:?} in {line:?}");
        shell.focus_document();
        assert_eq!(has_line(&mut shell), [true; 2], "{command}: without the focus");
        end_operation(&shell);
        assert_eq!((has_line(&mut shell), is_drawn(&mut shell, FOCUS_LINE)), ([false; 2], false), "{command}: at the end");
        assert_eq!(bounds_of(&mut shell, BOX), whole, "{command}");
    }
}

/// Covers QUICKFIND-050: the part goes from left to right and back, and stays inside the line.
#[test]
fn line_when_time_passes_should_have_its_part_go_back_and_forth() {
    // Arrange
    let mut shell = opened_in_files().expect("the box opens");
    shell.start(FIND_ALL, &[]);
    shell.settle();
    let line = bounds_of(&mut shell, LINE);

    // Act
    let parts: Vec<Bounds<Pixels>> = (0..100)
        .map(|_| {
            shell.context.executor().advance_clock(Duration::from_millis(50));
            window(&mut shell).update(Window::simulate_next_frame);
            bounds_of(&mut shell, PART)
        })
        .collect();

    // Assert
    let has_gone = |is_there: fn(Pixels, Pixels) -> bool| parts.windows(2).any(|pair| is_there(pair[1].left(), pair[0].left()));
    assert!(has_gone(|now, before| now > before) && has_gone(|now, before| now < before), "{parts:?}");
    assert!(parts.iter().all(|part| part.left() >= line.left() - px(0.6) && part.right() <= line.right() + px(0.6)), "{parts:?} in {line:?}");
}

/// Covers QUICKFIND-050: a search or a replacement in the document alone that takes longer has the line too, until its end.
#[test]
fn line_when_the_document_is_searched_for_long_should_move_until_the_end() {
    for (command, pairs) in [(SET_CHOICE, vec![("choice", "text"), ("value", "car")]), (REPLACE_ALL, Vec::new())] {
        // Arrange
        let mut shell = ready_to_replace(&"cart ".repeat(20_000), ("cart", "bag")).expect("the box opens");
        shell.start(command, &pairs);

        // Act
        let has_moved = comes_while_time_passes(&mut shell);
        shell.settle();

        // Assert
        assert!(has_moved, "{command}: no line came");
        assert_eq!(has_line(&mut shell), [false; 2], "{command}");
    }
}

/// Covers QUICKFIND-044 and QUICKFIND-050: what an agent does was not started in the box, so no line says that it runs.
#[test]
fn line_when_an_agent_searches_should_not_be_there() {
    // Arrange
    let mut shell = ready_to_replace(&"cart ".repeat(20_000), ("cart", "bag")).expect("the box opens");
    shell.start_as_an_agent(FIND_NEXT, &[("text", "car")]);

    // Act
    let has_moved = comes_while_time_passes(&mut shell);

    // Assert
    assert!(!has_moved);
}

/// Covers QUICKFIND-024 and QUICKFIND-050: a replacement goes on when the box closes, so the line is there again when the box opens meanwhile.
#[test]
fn line_when_the_box_opens_again_during_a_replacement_should_be_there() {
    // Arrange
    let mut shell = opened_in_files().expect("the box opens");
    shell.start(REPLACE_ALL, &[]);
    shell.settle();
    shell.run(CLOSE, &[]);
    let while_closed = has_line(&mut shell);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    assert_eq!((while_closed, has_line(&mut shell)), ([false; 2], [true; 2]));
    end_operation(&shell);
    assert_eq!(has_line(&mut shell), [false; 2]);
}
