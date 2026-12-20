//! Integration tests for what other features are told and can ask for when they search through the commands of Find in Files (QUICKFIND-035).

use std::{cell::RefCell, rc::Rc};

use rustide_commands::CommandOutcome;
use rustide_user_interface::{FileSearchOutcome, FileSearches};
use serde_json::json;

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FindShell, SEARCH, STOP, many_files, operation, refusal, value_at},
    replace_shell::REPLACE_ALL,
};

/// The ends of searches that a follower was told of, oldest first: the number of the operation and what came of it in words.
type ToldEnds = Rc<RefCell<Vec<(u64, String)>>>;

/// Returns what a follower of the searches in `shell` is told from now on.
fn told_ends(shell: &FindShell) -> ToldEnds {
    let told = ToldEnds::default();
    let noted = Rc::clone(&told);
    shell.context.update(|app| {
        FileSearches::follow(
            app,
            Rc::new(move |end, _| {
                let outcome = match end.outcome {
                    FileSearchOutcome::WentTo(path) => format!("went to {}", path.file_name().unwrap_or_default().to_string_lossy()),
                    FileSearchOutcome::Listed(count) => format!("listed {count}"),
                    FileSearchOutcome::NotFound => "not found".to_owned(),
                    FileSearchOutcome::Stopped => "stopped".to_owned(),
                };
                noted.borrow_mut().push((end.operation, outcome));
            }),
        );
    });
    told
}

/// Every operation ends once, with what came of it.
#[test]
fn report_when_an_operation_ends_should_tell_what_came_of_it() {
    for (command, text, expected) in [
        (FIND_NEXT, "Total", "went to File000.txt"),
        (FIND_NEXT, "bicycle", "not found"),
        (FIND_ALL, "Total", "listed 4"),
        (FIND_ALL, "bicycle", "not found"),
        (REPLACE_ALL, "Total", "listed 6"),
        (REPLACE_ALL, "bicycle", "not found"),
    ] {
        // Arrange
        let files = many_files(2);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        let told = told_ends(&shell);
        let new_text = (command == REPLACE_ALL).then_some(("newText", "Sum"));
        let arguments: Vec<_> = [("text", text), ("lookIn", "entire-solution")].into_iter().chain(new_text).collect();

        // Act
        let outcome = shell.run(command, &arguments);

        // Assert
        let number = operation(&outcome).expect("the operation starts");
        assert_eq!(told.take(), [(number, expected.to_owned())], "{command} {text}");
    }
}

/// An operation also ends when another one takes its place, and when it is stopped by its number. One that does not run cannot be stopped.
#[test]
fn stop_when_given_an_operation_should_end_only_that() {
    // Arrange
    let files = many_files(2);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let told = told_ends(&shell);
    let arguments = [("text", "Total"), ("lookIn", "entire-solution")];
    let start = |command| operation(&shell.start(command, &arguments)).expect("the operation starts");
    let (replaced, step, search) = (start(FIND_NEXT), start(FIND_NEXT), start(FIND_ALL));
    let after_starting = told.take();

    // Act
    let of_step = shell.start(STOP, &[("operation", &step.to_string())]);
    let after_step = told.take();
    let again = shell.start(STOP, &[("operation", &step.to_string())]);
    let of_search = shell.start(STOP, &[("operation", &search.to_string())]);
    shell.settle();

    // Assert
    assert_eq!((after_starting, after_step), (vec![(replaced, "stopped".to_owned())], vec![(step, "stopped".to_owned())]));
    assert_eq!((of_step, of_search), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(refusal(&again).is_some_and(|message| message.contains("not running")), "{again:?}");
    assert_eq!(told.take(), [(search, "stopped".to_owned())]);
}

/// Covers QUICKFIND-011 and QUICKFIND-035: a step can begin elsewhere than at the caret, but never finds the match again that is selected.
#[test]
fn find_next_when_given_a_place_should_begin_there_unless_a_match_is_selected() {
    for (selection, start_at, expected) in [((15, 15), "12", (3, 1)), ((12, 17), "12", (3, 7)), ((0, 2), "0", (1, 1))] {
        // Arrange
        let files = many_files(1);
        let shell = FindShell::new(&files).expect("the shell can be set up");
        shell.open(&files.path("Shop/App/File000.txt"));
        shell.run("editor.set-selection", &[("anchor", &selection.0.to_string()), ("head", &selection.1.to_string())]);

        // Act
        shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", "current-document"), ("startAt", start_at)]);

        // Assert
        let step = value_at(&shell.state(SEARCH), "/step").clone();
        assert_eq!([&step["line"], &step["column"]], [&json!(expected.0), &json!(expected.1)], "{selection:?} from {start_at}");
    }
}

/// An argument that makes no sense is refused before anything begins.
#[test]
fn find_next_when_an_argument_makes_no_sense_should_refuse() {
    // Arrange
    let files = many_files(1);
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for (name, value) in [("startAt", "here"), ("startAt", "-1"), ("isApart", "maybe"), ("moveFocus", "perhaps")] {
        // Act
        let outcome = shell.run(FIND_NEXT, &[("text", "Total"), (name, value)]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|message| message.contains(name)), "{name}: {outcome:?}");
    }
}
