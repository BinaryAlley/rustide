//! Integration tests for the part of the current document that Find in Files searches (FINDFILES-010, FINDFILES-087): all of it, the selection or the block at
//! the caret, whose limits and label are those of QUICKFIND-038. Here the block is a paragraph, since no language is known; that of a C# file is tested in
//! `rustide-cli`. What the tests had to settle: each round button says whether it is chosen, `isChecked`, and the debug selector in [`radio_button`].

use std::path::PathBuf;

use gpui::{VisualTestContext, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FIND_PREVIOUS, FindShell, REFRESH, RESULTS, SEARCH, items, refusal, value_at},
    replace_shell::REPLACE_NEXT,
    window_shell::{LOOK_IN_BOX, SET_CHOICE, WindowShell, bounds_of, button, check_box, click, press, selector, type_text},
};

/// The part of the document, as arguments, choices and states name it.
const DOCUMENT_PART: &str = "documentPart";

/// The parts from top to bottom, each with its name and what its button says with the caret in a paragraph.
pub(crate) const PARTS: [(&str, &str); 3] =
    [("entire-document", "Entire document"), ("current-selection", "Current selection"), ("current-block", "Current block (Current Paragraph)")];

/// Two paragraphs with an empty line between them. `Total` is in lines 1, 2 (twice), 4 and 5.
const TEXT: &str = "Total 1\n  Total 2 Total 3\n\nTotal 4\nlast Total 5\n";

/// The bytes from the second letter of the first `Total` to the end of the second one, so that only the latter is wholly inside.
const FROM_INSIDE_A_MATCH: (usize, usize) = (1, 15);

/// The bytes of both `Total` in line 2 and what is between them.
const LINE_TWO: (usize, usize) = (10, 23);

/// A caret on the empty line, where there is no block.
const ON_THE_EMPTY_LINE: (usize, usize) = (26, 26);

/// A caret in line 4, in the second paragraph.
const IN_THE_SECOND: (usize, usize) = (30, 30);

/// The bytes of line 4.
const LINE_FOUR: (usize, usize) = (27, 34);

/// The line and the column of the first match of each line in [`TEXT`].
const EVERYWHERE: [(u64, u64); 4] = [(1, 1), (2, 3), (4, 1), (5, 6)];

/// Returns the debug selector of the round button of the part `part`.
pub(crate) fn radio_button(part: &str) -> &'static str {
    selector(format!("find-window-radio-button-{part}"))
}

/// Returns a solution with the file `notes.txt`, which holds [`TEXT`], and one beside it with the same text, and the path of the first one.
fn notes() -> (SolutionOnDisk, PathBuf) {
    let mut files = SolutionOnDisk::new();
    let path = files.write("Shop/App/notes.txt", TEXT);
    files.write("Shop/App/other.txt", TEXT);
    files.add_project("App", &["Shop/App/notes.txt", "Shop/App/other.txt"]);
    (files, path)
}

/// Selects the bytes from `anchor` to `head` in the active document, as the user does.
fn select(shell: &FindShell, (anchor, head): (usize, usize)) {
    let outcome = shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    assert_eq!(outcome, CommandOutcome::Completed);
}

/// Returns a shell with `notes.txt` open and `selected` selected, the solution's files, and the path of the document.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_selection(selected: (usize, usize)) -> Result<(FindShell, SolutionOnDisk, PathBuf), String> {
    let (files, path) = notes();
    let shell = FindShell::new(&files)?;
    shell.open(&path);
    // Nobody has needed the blocks yet, so this is refused, and they are known afterwards.
    shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, "current-block")]);
    select(&shell, selected);
    Ok((shell, files, path))
}

/// Returns the shell with `notes.txt` open and `selected` selected, the window "Find and Replace" with `Total` as the search text and Current document as the
/// place, and the files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(selected: (usize, usize)) -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let (files, path) = notes();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.open(&path);
    let mut find_window = windows.open_find_window();
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "Total");
    windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", "current-document")]);
    select(&windows.shell, selected);
    find_window.run_until_parked();
    Ok((windows, find_window, files))
}

/// Returns the round buttons in the order in which the window lists them, each with `fields`.
fn round_buttons(windows: &WindowShell, fields: &[&str]) -> Vec<Value> {
    let controls = windows.find_window("controls").as_array().cloned().unwrap_or_default();
    let round = controls.iter().filter(|control| value_at(control, "/kind") == "radioButton");
    round.map(|control| fields.iter().map(|field| control.get(field).cloned()).collect()).collect()
}

/// Returns the parts whose buttons are chosen.
fn chosen(windows: &WindowShell) -> Vec<Value> {
    let buttons = round_buttons(windows, &["id", "isChecked"]);
    buttons.iter().filter(|button| value_at(button, "/1") == true).map(|button| value_at(button, "/0").clone()).collect()
}

/// Returns the line and the column of each result.
fn found(shell: &FindShell) -> Vec<(u64, u64)> {
    let number = |item: &Value, field: &str| item[field].as_u64().unwrap_or_default();
    items(&shell.results()).iter().map(|item| (number(item, "line"), number(item, "column"))).collect()
}

/// Covers FINDFILES-003, FINDFILES-010 and FINDFILES-087: three round buttons with the names of the spec, the first one chosen, one under the other and under
/// the box Look in.
#[test]
fn current_document_when_chosen_should_offer_its_three_parts() {
    // Arrange
    let (windows, mut find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");

    // Act
    let shown = round_buttons(&windows, &["id", "text", "isChecked", "isEnabled", "isImplemented"]);

    // Assert
    assert_eq!(shown, PARTS.map(|(part, text)| json!([part, text, part == "entire-document", true, true])));
    let rows = PARTS.map(|(part, _)| bounds_of(&mut find_window, radio_button(part)));
    let [look_in, append] = [LOOK_IN_BOX, check_box("appendResults")].map(|part| bounds_of(&mut find_window, part));
    assert!(rows[0].top() >= look_in.bottom() && rows[2].bottom() <= append.top(), "{look_in:?}, {rows:?}, {append:?}");
    assert!(rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top() + px(1.0) && pair[0].left() == pair[1].left()), "{rows:?}");
    assert!(rows[0].left() >= look_in.left() - px(1.0), "{rows:?}, {look_in:?}");
}

/// Covers FINDFILES-010 and FINDFILES-079: a click chooses one of them, and so does Space while it has the focus. The others are not chosen then.
#[test]
fn round_button_when_clicked_or_space_is_pressed_should_be_the_only_one_chosen() {
    for uses_keyboard in [false, true] {
        // Arrange
        let (windows, mut find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");

        for part in ["current-selection", "current-block", "entire-document", "current-block"] {
            // Act
            if uses_keyboard {
                let mut presses = 0..40;
                while windows.find_window("focusedControl") != part && presses.next().is_some() {
                    press(&mut find_window, "tab");
                }
                press(&mut find_window, "space");
            } else {
                click(&mut find_window, radio_button(part));
            }

            // Assert
            assert_eq!((chosen(&windows), windows.find_window("focusedControl")), (vec![json!(part)], json!(part)), "with the keyboard: {uses_keyboard}");
            assert_eq!(windows.shell.state(SEARCH)[DOCUMENT_PART], part, "with the keyboard: {uses_keyboard}");
            assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null, "choosing {part} searches already");
        }
    }
}

/// Covers FINDFILES-010, FINDFILES-087, QUICKFIND-034 and QUICKFIND-038: Find All in the window finds the matches that are wholly inside the chosen part, and
/// the line that repeats the search names the part.
#[test]
fn find_all_when_a_part_is_chosen_should_find_only_what_is_wholly_inside() {
    let block = "Current block (Current Paragraph)";
    let cases = [
        ("entire-document", LINE_TWO, &EVERYWHERE[..], "Current document"),
        ("current-selection", LINE_TWO, &[(2, 3)], "Current selection"),
        ("current-selection", FROM_INSIDE_A_MATCH, &[(2, 3)], "Current selection"),
        ("current-selection", (33, 36), &[], "Current selection"),
        ("current-block", LINE_TWO, &EVERYWHERE[..2], block),
        ("current-block", IN_THE_SECOND, &EVERYWHERE[2..], block),
    ];
    for (part, selected, expected, name) in cases {
        // Arrange
        let (windows, mut find_window, _files) = opened(selected).expect("the shell can be set up");
        click(&mut find_window, radio_button(part));

        // Act
        click(&mut find_window, button(FIND_ALL));
        windows.shell.settle();

        // Assert
        let results = windows.shell.results();
        assert_eq!(found(&windows.shell), expected, "{part} with {selected:?}: {results}");
        assert_eq!((&results["search"]["lookIn"], &results["search"][DOCUMENT_PART]), (&json!("current-document"), &json!(part)), "{selected:?}");
        assert_eq!(results["counts"]["matchingLines"], expected.len(), "{part} with {selected:?}");
        assert_eq!(windows.results_window("description"), format!("Find all \"Total\", {name}"), "{part} with {selected:?}");
    }
}

/// Covers FINDFILES-011 and FINDFILES-033: in a line that is selected in part, only the match in the selection is marked, and unsaved changes count.
#[test]
fn find_all_when_a_part_of_a_line_is_selected_should_mark_only_the_match_in_it() {
    // Arrange
    let (shell, _files, path) = with_selection((0, 0)).expect("the shell can be set up");
    shell.edit(&path, (0, 0), "Total ");
    // Six bytes were put before everything, so this is the second match of line 2.
    select(&shell, (24, 29));

    // Act
    let results = shell.find("Total", &[("lookIn", "current-document"), (DOCUMENT_PART, "current-selection")]);

    // Assert
    assert_eq!(found(&shell), [(2, 11)], "{results}");
    assert_eq!(results["results"][0]["highlights"].as_array().map(Vec::len), Some(1), "{results}");
}

/// Covers FINDFILES-023 and QUICKFIND-038: Find Next stays in the block and begins again at its start.
#[test]
fn find_next_when_the_part_is_the_block_should_stay_in_it() {
    // Arrange
    let (shell, _files, _path) = with_selection(IN_THE_SECOND).expect("the shell can be set up");

    // Act
    let lines = [(); 3].map(|()| {
        shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, "current-block")]);
        value_at(&shell.state(SEARCH), "/step/line").clone()
    });

    // Assert
    assert_eq!(lines, [5, 4, 5], "the caret is behind the start of the match in line 4");
}

/// Covers FINDFILES-023, FINDFILES-087 and QUICKFIND-034: the steps begin with the first match in the selection and stay in it, although each of them selects
/// a match, until the user selects something else.
#[test]
fn find_next_when_the_part_is_the_selection_should_stay_in_it_until_another_one_is_made() {
    // Arrange
    let (windows, mut find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");
    click(&mut find_window, radio_button("current-selection"));
    let mut step = || {
        click(&mut find_window, button(FIND_NEXT));
        windows.shell.settle();
        let search = windows.shell.state(SEARCH);
        ["/step/line", "/step/column"].map(|field| value_at(&search, field).clone())
    };

    // Act
    let in_the_first = [(); 3].map(|()| step());
    select(&windows.shell, LINE_FOUR);
    let in_the_second = [(); 2].map(|()| step());

    // Assert
    assert_eq!(in_the_first, [[2, 3], [2, 11], [2, 3]]);
    assert_eq!(in_the_second, [[4, 1], [4, 1]]);
}

/// Covers FINDFILES-010 and FINDFILES-051: Replace All changes nothing outside the part.
#[test]
fn replace_all_when_a_part_is_chosen_should_change_only_what_is_inside() {
    let cases = [
        ("current-selection", LINE_TWO, "Total 1\n  Sum 2 Sum 3\n\nTotal 4\nlast Total 5\n"),
        ("current-block", IN_THE_SECOND, "Total 1\n  Total 2 Total 3\n\nSum 4\nlast Sum 5\n"),
    ];
    for (part, selected, expected) in cases {
        // Arrange
        let (shell, _files, path) = with_selection(selected).expect("the shell can be set up");

        // Act
        let results = shell.replace("Total", "Sum", &[("lookIn", "current-document"), (DOCUMENT_PART, part)]);

        // Assert
        assert_eq!(shell.text_in_editor(&path).as_deref(), Some(expected), "{part}");
        assert_eq!(value_at(&results, "/counts/replacements"), 2, "{part}: {results}");
    }
}

/// Covers FINDFILES-038 and QUICKFIND-038: Refresh searches the block where it has moved to, not the one at the caret.
#[test]
fn refresh_when_text_was_put_before_the_block_should_search_where_it_is_now() {
    // Arrange
    let (shell, _files, path) = with_selection(IN_THE_SECOND).expect("the shell can be set up");
    shell.find("Total", &[("lookIn", "current-document"), (DOCUMENT_PART, "current-block")]);
    let before = found(&shell);
    shell.edit(&path, (0, 0), "Total\n\n");
    shell.settle();

    // Act
    shell.run(REFRESH, &[]);

    // Assert
    assert_eq!((before, found(&shell)), (vec![(4, 1), (5, 6)], vec![(6, 1), (7, 6)]));
}

/// Covers FINDFILES-010: the part counts for the current document only, so that another place is searched as a whole.
#[test]
fn find_all_when_another_place_is_chosen_should_ignore_the_part() {
    // Arrange
    let (shell, _files, _path) = with_selection(LINE_TWO).expect("the shell can be set up");

    // Act
    let outcome = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", "entire-solution"), (DOCUMENT_PART, "current-selection")]);

    // Assert
    assert_eq!(shell.results()["resultCount"], 8, "{outcome:?}");
}

/// Covers FINDFILES-061 and FINDFILES-087: a part that does not exist is refused with the reason, and nothing is searched or chosen.
#[test]
fn find_all_when_there_is_no_such_part_should_refuse() {
    // Arrange
    let (windows, _find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");
    let before = windows.shell.state(SEARCH);
    let cases = [
        (FIND_ALL, vec![("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, "the-end")]),
        (SET_CHOICE, vec![("choice", DOCUMENT_PART), ("value", "the-end")]),
        (SET_CHOICE, vec![("choice", DOCUMENT_PART), ("value", "")]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = windows.shell.run(command, &arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.trim().is_empty()), "{command}: {outcome:?}");
        assert_eq!((windows.shell.state(SEARCH), windows.shell.state(RESULTS)["search"].clone()), (before.clone(), Value::Null), "{command}");
    }
    assert_eq!(before[DOCUMENT_PART], "entire-document");
}

/// Covers FINDFILES-087: without a selection, and on an empty line, that round button is disabled and a click on it chooses nothing. It can be used again as
/// soon as there is one.
#[test]
fn round_button_when_there_is_no_such_part_should_be_disabled() {
    for (selected, part, text) in [(IN_THE_SECOND, "current-selection", "Current selection"), (ON_THE_EMPTY_LINE, "current-block", "Current block")] {
        // Arrange
        let (windows, mut find_window, _files) = opened(selected).expect("the shell can be set up");
        let look = || ["text", "isEnabled"].map(|field| windows.control(part)[field].clone());
        let without = look();

        // Act
        click(&mut find_window, radio_button(part));

        // Assert
        assert_eq!(without, [json!(text), json!(false)], "{part}");
        assert_eq!(chosen(&windows), ["entire-document"], "{part}");
        select(&windows.shell, LINE_TWO);
        assert_eq!(look()[1], true, "{part}");
    }
}

/// Covers FINDFILES-087: a command that names a part that is not there is refused with the reason, and nothing is searched.
#[test]
fn find_all_when_the_part_is_not_there_should_refuse() {
    for (selected, part) in [(IN_THE_SECOND, "current-selection"), (ON_THE_EMPTY_LINE, "current-selection"), (ON_THE_EMPTY_LINE, "current-block")] {
        for command in [FIND_ALL, FIND_NEXT] {
            // Arrange
            let (shell, _files, _path) = with_selection(selected).expect("the shell can be set up");

            // Act
            let outcome = shell.run(command, &[("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, part)]);

            // Assert
            assert!(refusal(&outcome).is_some_and(|reason| !reason.trim().is_empty()), "{part}, {command}: {outcome:?}");
            assert_eq!(shell.state(RESULTS)["search"], Value::Null, "{part}, {command}");
            assert_eq!(shell.state(SEARCH)["step"], Value::Null, "{part}, {command}");
            let entire = shell.run(command, &[("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, "entire-document")]);
            assert!(matches!(entire, CommandOutcome::Started { .. }), "{command}: {entire:?}");
        }
    }
}

/// Covers FINDFILES-087: a part that was chosen and is gone when the search begins counts as the entire document.
#[test]
fn find_all_when_the_chosen_part_is_gone_should_search_the_entire_document() {
    for (part, afterwards) in [("current-selection", IN_THE_SECOND), ("current-block", ON_THE_EMPTY_LINE)] {
        // Arrange
        let (windows, mut find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");
        click(&mut find_window, radio_button(part));
        let before = chosen(&windows);
        select(&windows.shell, afterwards);

        // Act
        click(&mut find_window, button(FIND_ALL));
        windows.shell.settle();

        // Assert
        assert_eq!(before, [part]);
        assert_eq!(found(&windows.shell), EVERYWHERE, "{part}");
        assert_eq!(windows.results_window("description"), "Find all \"Total\", Current document", "{part}");
    }
}

/// Covers FINDFILES-007 and FINDFILES-087: the place is kept over a restart, and the part is the entire document then.
#[test]
fn document_part_when_rustide_is_started_again_should_be_the_entire_document() {
    // Arrange
    let (files, path) = notes();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    shell.open(&path);
    select(&shell, LINE_TWO);
    shell.find("Total", &[("lookIn", "current-document"), (DOCUMENT_PART, "current-selection")]);
    let choices = |of: &FindShell| ["lookIn", DOCUMENT_PART].map(|field| of.state(SEARCH)[field].clone());
    let before = choices(&shell);
    drop(shell);

    // Act
    let restarted = FindShell::with_settings(Some(folder.path()), 1).expect("the shell can be set up");

    // Assert
    assert_eq!(before, ["current-document", "current-selection"]);
    assert_eq!(choices(&restarted), ["current-document", "entire-document"]);
}

/// Covers FINDFILES-023, FINDFILES-087 and QUICKFIND-034: Find Previous begins with the last match in the selection.
#[test]
fn find_previous_when_the_part_is_the_selection_should_begin_at_its_end() {
    // Arrange
    let (shell, _files, _path) = with_selection(LINE_TWO).expect("the shell can be set up");

    // Act
    let columns = [(); 3].map(|()| {
        shell.run(FIND_PREVIOUS, &[("text", "Total"), ("lookIn", "current-document"), (DOCUMENT_PART, "current-selection")]);
        value_at(&shell.state(SEARCH), "/step/column").clone()
    });

    // Assert
    assert_eq!(columns, [11, 3, 11]);
}

/// Covers FINDFILES-050 and FINDFILES-087: Replace Next goes through the part, whose end moves with the new texts, and then finds nothing more.
#[test]
fn replace_next_when_a_part_is_chosen_should_replace_one_match_after_the_other_in_it() {
    let cases = [
        ("current-selection", LINE_TWO, "Total 1\n  Sum 2 Sum 3\n\nTotal 4\nlast Total 5\n"),
        ("current-block", (27, 27), "Total 1\n  Total 2 Total 3\n\nSum 4\nlast Sum 5\n"),
    ];
    for (part, selected, expected) in cases {
        // Arrange
        let (shell, _files, path) = with_selection(selected).expect("the shell can be set up");

        // Act
        let statuses = [(); 3].map(|()| {
            shell.run(REPLACE_NEXT, &[("text", "Total"), ("newText", "Sum"), ("lookIn", "current-document"), (DOCUMENT_PART, part)]);
            value_at(&shell.state(SEARCH), "/step/status").clone()
        });

        // Assert
        assert_eq!(statuses, ["found", "found", "notFound"], "{part}");
        assert_eq!(shell.text_in_editor(&path).as_deref(), Some(expected), "{part}");
    }
}

/// Covers FINDFILES-087: while the blocks of a text that was just edited are not known, nothing is searched, not even the entire document, and the round button
/// stays as it is.
#[test]
fn find_all_when_the_block_is_not_known_yet_should_refuse() {
    // Arrange
    let (windows, mut find_window, files) = opened(LINE_TWO).expect("the shell can be set up");
    click(&mut find_window, radio_button("current-block"));
    windows.shell.edit(&files.path("Shop/App/notes.txt"), (0, 0), "Total ");

    // Act
    let outcome = windows.shell.start(FIND_ALL, &[("text", "Total")]);
    let button_meanwhile = windows.control("current-block")["isEnabled"].clone();
    windows.shell.settle();
    let afterwards = windows.shell.run(FIND_ALL, &[("text", "Total")]);

    // Assert
    assert!(refusal(&outcome).is_some_and(|reason| reason.contains("block")), "{outcome:?}");
    assert_eq!(button_meanwhile, true);
    assert!(matches!(afterwards, CommandOutcome::Started { .. }), "{afterwards:?}");
    assert_eq!(found(&windows.shell), [(1, 1), (2, 3)]);
}

/// Covers FINDFILES-013 and FINDFILES-087: file types that cannot be used do not stop a search in the current document, whose window has no box for them.
#[test]
fn find_all_when_the_file_types_are_wrong_should_search_the_current_document_anyway() {
    // Arrange
    let (windows, _find_window, _files) = opened(LINE_TWO).expect("the shell can be set up");

    // Act
    windows.shell.run(SET_CHOICE, &[("choice", "fileTypes"), ("value", &"*.cs;".repeat(20_000))]);

    // Assert
    assert_eq!(windows.find_window("message"), Value::Null);
    assert_eq!(windows.control(FIND_ALL)["isEnabled"], true);
}
