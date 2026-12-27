//! Integration tests for finding and replacing in the two texts of a comparison (COMPARE-047, COMPARE-053).

use std::path::PathBuf;

use rustide_commands::{CommandId, CommandOutcome};
use rustide_editor::DisplayRow;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, SEARCH_CLOSED_TO_AGENTS, SharedSearch, StateRegistry, active_document};
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::{marks::Marks, quick_find_shell::QuickFindShell, replace_shell::open_to_replace};

/// The text of the file, with two matches of "word" more than the earlier one.
const NOW: &str = "first word\nword word\nlast\n";

/// The earlier text.
const EARLIER: &str = "first word\nlast\n";

/// Opens a comparison of [`EARLIER`] with a file that holds [`NOW`], whose tab stays open too.
///
/// # Errors
///
/// Returns why there is none.
fn compare(shell: &QuickFindShell) -> Result<(), String> {
    compare_texts(shell, EARLIER, NOW)
}

/// Opens a comparison of `earlier` with a file that holds `now`, whose tab stays open too.
///
/// # Errors
///
/// Returns why there is none.
fn compare_texts(shell: &QuickFindShell, earlier: &str, now: &str) -> Result<(), String> {
    let file = PathBuf::from(shell.open("Sample.txt", now)?);
    let comparison = ComparisonWithFile {
        file: file.clone(),
        earlier_path: file,
        earlier_version: "a1b2c3d4".into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    shell.context.update(|app| comparison.open(app))?;
    shell.settle();
    Ok(())
}

/// Returns the text on `side` and the start and end of what is selected there.
///
/// # Errors
///
/// Returns that no comparison is active or its text is not there.
fn side(shell: &QuickFindShell, side: ComparedSide) -> Result<(String, usize, usize), String> {
    shell.context.read(|app| {
        let entry = active_document(app).ok_or("no tab is open")?;
        let comparison = entry.view().clone().downcast::<ComparisonDocument>().map_err(|_| "the active tab is no comparison")?;
        let model = comparison.read(app).editor(side).read(app).model().ok_or("the text is not there")?;
        let selected = model.selection().range();
        Ok((model.snapshot().to_text(), selected.start.get(), selected.end.get()))
    })
}

/// Returns the state of the box of the text that is called `side`.
fn box_of(shell: &QuickFindShell, side: &str) -> Value {
    let boxes = shell.state("quick-find.boxes");
    boxes.as_array().and_then(|all| all.iter().find(|entry| entry["side"] == side)).cloned().unwrap_or_default()
}

/// Covers COMPARE-047: the box is that of the side with the keyboard, each side has its own, and a step selects a match on that side only.
#[test]
fn quick_find_when_run_in_a_comparison_should_search_the_side_with_the_keyboard() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");

    // Act
    let opened = shell.run("edit.quick-find", &[]);

    // Assert
    shell.find("word");
    let right = box_of(&shell, "right");
    let closed_left = box_of(&shell, "left");
    shell.run("comparison.switch-side", &[]);
    shell.run("edit.quick-find", &[]);
    shell.find("word");
    let left = box_of(&shell, "left");
    let before = side(&shell, ComparedSide::Right).expect("the right text is there");
    shell.run("comparison.go-to-difference", &[("index", "0")]);
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!((&right["isOpen"], &right["matchCount"]), (&Value::Bool(true), &3.into()), "{right}");
    assert_eq!(closed_left["isOpen"], false, "{closed_left}");
    assert_eq!((&left["isOpen"], &left["matchCount"]), (&Value::Bool(true), &1.into()), "{left}");
    assert_eq!(before.0, NOW);
}

/// Covers COMPARE-047: a step from match to match stays in the side.
#[test]
fn find_next_when_the_left_text_has_the_keyboard_should_select_a_match_there() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    shell.run("comparison.switch-side", &[]);
    shell.run("edit.quick-find", &[]);
    shell.find("last");
    let right_before = side(&shell, ComparedSide::Right).expect("the right text is there");

    // Act
    let outcome = shell.run("quick-find.find-next", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(side(&shell, ComparedSide::Left), Ok((EARLIER.to_owned(), 11, 15)));
    assert_eq!(side(&shell, ComparedSide::Right), Ok(right_before));
}

/// Covers COMPARE-047 and COMPARE-048: what is replaced at the right is replaced in the document, and the left text stays as it is.
#[test]
fn replace_all_when_run_in_a_comparison_should_change_the_right_text_only() {
    for (is_left, expected) in [(false, "first term\nterm term\nlast\n"), (true, NOW)] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        compare(&shell).expect("the comparison opens");
        if is_left {
            shell.run("comparison.switch-side", &[]);
        }
        open_to_replace(&shell, ("word", "term"));

        // Act
        let outcome = shell.run("quick-find.replace-all", &[]);

        // Assert
        let texts = [ComparedSide::Left, ComparedSide::Right].map(|each| side(&shell, each).map(|(text, ..)| text));
        assert_eq!(texts, [Ok(EARLIER.to_owned()), Ok(expected.to_owned())], "left: {is_left}: {outcome:?}");
    }
}

/// Covers COMPARE-047: one match after the other can be replaced at the right.
#[test]
fn replace_next_when_run_at_the_right_should_replace_the_selected_match() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    open_to_replace(&shell, ("last", "end"));
    shell.run("quick-find.find-next", &[]);

    // Act
    let outcome = shell.run("quick-find.replace-next", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(side(&shell, ComparedSide::Right).map(|(text, ..)| text), Ok("first word\nword word\nend\n".to_owned()));
}

/// Covers COMPARE-105 until agents may read comparisons: an agent neither searches one nor reads what was searched for there.
#[test]
fn quick_find_when_an_agent_asks_in_a_comparison_should_refuse() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    shell.run("edit.quick-find", &[]);
    shell.find("last");

    // Act
    let outcome = shell.run_as_an_agent("edit.quick-find", &[]);

    // Assert
    let told = shell.as_an_agent(|app| StateRegistry::read(app, "quick-find.boxes")).unwrap_or_default();
    assert_ne!(outcome, CommandOutcome::Completed);
    assert!(told.as_array().is_some_and(|all| all.iter().all(|entry| entry.get("side").is_none())), "{told}");
    assert!(shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new("edit.quick-find"))), "a person can still search it");
}

/// Covers COMPARE-105: the refusal says that agents cannot search in a comparison, and not that it has no text or that its folder is closed, which would be
/// wrong: the file is open to the agent. The same holds for the words that a person took from there to search for them.
#[test]
fn quick_find_when_an_agent_is_refused_in_a_comparison_should_tell_the_right_reason() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare(&shell).expect("the comparison opens");
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "5")]);
    shell.run("edit.quick-find", &[]);
    shell.run("quick-find.find-next", &[]);
    shell.settle();

    // Act
    let outcome = shell.run_as_an_agent("edit.quick-find", &[]);

    // Assert
    let words = shell.as_an_agent(|app| AgentPermissions::check_needs(app, SharedSearch::last_query(app).needs()));
    assert_eq!(outcome, CommandOutcome::Failed { message: SEARCH_CLOSED_TO_AGENTS.into() });
    assert!(words.as_ref().is_err_and(|reason| reason.contains("comparison") && !reason.contains("folder")), "{words:?}");
}

/// The current text of a comparison with "word" in equal, removed and added lines.
const NOW_WITH_REMOVED: &str = "one word\nkept word\nnew word\n";

/// The earlier text, which has the removed lines. As one text the lines are: one word, word gone, kept word, last word gone, new word.
const EARLIER_WITH_REMOVED: &str = "one word\nword gone\nkept word\nlast word gone\n";

/// The matches of "word" in the order in which they are seen: whether each is in a removed line, and where it is in its text.
const WORDS_IN_ORDER: [(bool, usize, usize); 5] = [(false, 4, 8), (true, 9, 13), (false, 14, 18), (true, 34, 38), (false, 23, 27)];

/// Returns a shell with a comparison of `earlier` and `now` in one editor, with the caret in the first line.
///
/// # Errors
///
/// Returns why there is none.
fn compare_inline(earlier: &str, now: &str) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    compare_texts(&shell, earlier, now)?;
    show_as(&shell, "inline");
    shell.run("edit.go-to-line", &[("line", "1")]);
    Ok(shell)
}

/// Shows the comparison in `mode`.
fn show_as(shell: &QuickFindShell, mode: &str) {
    shell.run("comparison.set-view-mode", &[("mode", mode)]);
    shell.settle();
}

/// Returns whether the selection is in a removed line, and where it is in its text.
///
/// # Errors
///
/// Returns that no comparison is active or its text is not there.
fn selected_in_order(shell: &QuickFindShell) -> Result<(bool, usize, usize), String> {
    let [left, right] = [side(shell, ComparedSide::Left)?, side(shell, ComparedSide::Right)?];
    let is_removed = right.1 == right.2;
    let (_, start, end) = if is_removed { left } else { right };
    Ok((is_removed, start, end))
}

/// Covers COMPARE-053: one box counts the matches of both texts, those of an equal line once, whichever text has the caret.
#[test]
fn quick_find_when_both_texts_are_in_one_editor_should_count_through_both() {
    for is_left in [false, true] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        compare_texts(&shell, EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
        if is_left {
            shell.run("comparison.switch-side", &[]);
            shell.run("edit.go-to-line", &[("line", "2")]);
        }
        show_as(&shell, "inline");

        // Act
        let opened = shell.run("edit.quick-find", &[]);

        // Assert
        shell.find("word");
        let (right, left) = (box_of(&shell, "right"), box_of(&shell, "left"));
        assert_eq!(opened, CommandOutcome::Completed);
        assert_eq!((&right["isOpen"], &right["matchCount"]), (&Value::Bool(true), &5.into()), "left: {is_left}: {right}");
        assert_eq!(left, Value::Null, "there is one box");
    }
}

/// Covers COMPARE-053: the steps go through the matches as they are seen, from the top to the bottom and back.
#[test]
fn find_next_when_both_texts_are_in_one_editor_should_go_through_removed_lines() {
    for (command, is_backwards) in [("quick-find.find-next", false), ("quick-find.find-previous", true)] {
        // Arrange
        let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
        shell.run("edit.quick-find", &[]);
        shell.find("word");
        let mut expected: Vec<_> = WORDS_IN_ORDER.into_iter().enumerate().map(|(index, place)| (index + 1, place)).collect();
        if is_backwards {
            expected.reverse();
        }
        expected.extend(expected.first().copied());

        // Act
        let visited: Vec<_> = expected
            .iter()
            .map(|_| {
                shell.run(command, &[]);
                let number = box_of(&shell, "right")["selectedMatch"].as_u64().and_then(|number| usize::try_from(number).ok());
                (number.unwrap_or_default(), selected_in_order(&shell).unwrap_or_default())
            })
            .collect();

        // Assert
        assert_eq!(visited, expected, "{command}");
    }
}

/// Covers COMPARE-053: a match can begin in a removed line and end in the line that is seen below it.
#[test]
fn find_next_when_a_match_reaches_into_the_other_text_should_select_it_in_both() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    shell.run("edit.quick-find", &[]);
    shell.choose("useRegularExpressions", "true");
    shell.find("word gone\\nkept");

    // Act
    shell.run("quick-find.find-next", &[]);

    // Assert
    let [left, right] = [ComparedSide::Left, ComparedSide::Right].map(|each| side(&shell, each).map(|(_, start, end)| (start, end)));
    assert_eq!(left, Ok((9, 23)), "it goes on in the equal line");
    assert_eq!(right, Ok((9, 13)));
    assert_eq!(box_of(&shell, "right")["selectedMatch"], 1);
}

/// Covers COMPARE-053 and COMPARE-048: only matches of the right text are replaced, and the message tells how many were passed over.
#[test]
fn replace_all_when_both_texts_are_in_one_editor_should_pass_over_removed_lines() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    open_to_replace(&shell, ("word", "term"));

    // Act
    shell.run("quick-find.replace-all", &[]);

    // Assert
    let texts = [ComparedSide::Left, ComparedSide::Right].map(|each| side(&shell, each).map(|(text, ..)| text));
    assert_eq!(texts, [Ok(EARLIER_WITH_REMOVED.to_owned()), Ok(NOW_WITH_REMOVED.replace("word", "term"))]);
    assert_eq!(shell.status(), "3 matches were replaced. 2 in removed lines were passed over.");
}

/// Covers COMPARE-053: when there are matches in removed lines only, nothing is replaced and the message says why.
#[test]
fn replace_all_when_only_removed_lines_match_should_say_so() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    open_to_replace(&shell, ("gone", "there"));

    // Act
    shell.run("quick-find.replace-all", &[]);

    // Assert
    assert_eq!(side(&shell, ComparedSide::Right).map(|(text, ..)| text), Ok(NOW_WITH_REMOVED.to_owned()));
    assert_eq!(shell.status(), "Nothing was replaced. 2 matches in removed lines were passed over.");
}

/// Covers COMPARE-053: replacing one after the other passes over the matches in removed lines too, also when one of them is selected.
#[test]
fn replace_next_when_both_texts_are_in_one_editor_should_pass_over_removed_lines() {
    // Arrange
    let shell = compare_inline("one word\nsame\nword gone\nend word\n", "one word\nsame\nend word\n").expect("the comparison opens");
    open_to_replace(&shell, ("word", "term"));
    shell.run("quick-find.find-next", &[]);

    // Act
    shell.run("quick-find.replace-next", &[]);

    // Assert
    let after_first = (side(&shell, ComparedSide::Right), selected_in_order(&shell), shell.status());
    shell.run("quick-find.find-previous", &[]);
    let in_removed = selected_in_order(&shell);
    shell.run("quick-find.replace-next", &[]);
    let after_second = side(&shell, ComparedSide::Right);
    let replaced_once = "one term\nsame\nend word\n".to_owned();
    assert_eq!(after_first.0, Ok((replaced_once.clone(), 18, 22)));
    assert_eq!(after_first.1, Ok((false, 18, 22)));
    assert_eq!(after_first.2, "1 match in removed lines was passed over.");
    assert_eq!(in_removed, Ok((true, 14, 18)));
    assert_eq!(after_second, Ok((replaced_once, 18, 22)), "the selected one cannot be replaced");
}

/// Covers COMPARE-053 and COMPARE-047: an edit and another mode change what is counted.
#[test]
fn set_view_mode_when_a_box_is_open_should_search_what_is_shown() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    open_to_replace(&shell, ("one word", "word word"));
    shell.run("quick-find.replace-all", &[]);
    shell.find("word");
    let inline = box_of(&shell, "right");

    // Act
    show_as(&shell, "sideBySide");

    // Assert
    let beside = box_of(&shell, "right");
    show_as(&shell, "inline");
    let again = box_of(&shell, "right");
    assert_eq!(inline["matchCount"], 7, "the line that was equal is a removed one and an added one now: {inline}");
    assert_eq!(beside["matchCount"], 4, "{beside}");
    assert_eq!(again["matchCount"], 7, "{again}");
}

/// Covers COMPARE-053: a box that is open at the left is closed when both texts come into one editor.
#[test]
fn set_view_mode_when_the_left_text_has_a_box_should_close_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    compare_texts(&shell, EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    shell.run("comparison.switch-side", &[]);
    shell.run("edit.quick-find", &[]);
    shell.find("word");

    // Act
    show_as(&shell, "inline");

    // Assert
    show_as(&shell, "sideBySide");
    assert_eq!(box_of(&shell, "left")["isOpen"], false);
}

/// Covers COMPARE-053: where a text ends without a line break, its last line is not taken together with the one that is seen below it.
#[test]
fn find_when_a_text_ends_without_a_line_break_should_keep_the_lines_apart() {
    // Arrange
    let shell = compare_inline("same\nab", "same\ncd").expect("the comparison opens");
    shell.run("edit.quick-find", &[]);

    for (text, expected) in [("abcd", 0), ("ab", 1), ("cd", 1), ("same", 1)] {
        // Act
        shell.find(text);

        // Assert
        assert_eq!(box_of(&shell, "right")["matchCount"], expected, "{text}");
    }
}

/// Covers COMPARE-053: the word at a caret in a removed line is the one that is looked for, from there on.
#[test]
fn find_next_selected_when_the_caret_is_in_a_removed_line_should_look_for_the_word_there() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    shell.run("edit.quick-find", &[]);
    shell.find("gone");
    shell.run("quick-find.find-next", &[]);

    // Act
    shell.run("quick-find.find-next-selected", &[]);

    // Assert
    assert_eq!(selected_in_order(&shell), Ok((true, 39, 43)));
}

/// Covers COMPARE-053 and QUICKFIND-037: the incremental search goes through removed lines too, and goes on after it has selected something there.
#[test]
fn incremental_search_when_both_texts_are_in_one_editor_should_go_through_removed_lines() {
    // Arrange
    let mut shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    shell.settle();
    shell.run("edit.incremental-search", &[]);

    // Act
    shell.type_text("gone");

    // Assert
    let first = selected_in_order(&shell);
    shell.run("edit.incremental-search", &[]);
    assert_eq!(first, Ok((true, 14, 18)));
    assert_eq!(selected_in_order(&shell), Ok((true, 39, 43)));
}

/// Covers COMPARE-105: with both texts in one editor an agent neither searches nor reads what was searched for there either.
#[test]
fn quick_find_when_an_agent_asks_in_one_editor_should_refuse() {
    // Arrange
    let shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    shell.run("edit.quick-find", &[]);
    shell.find("gone");

    // Act
    let outcomes = ["edit.quick-find", "quick-find.find-next"].map(|id| shell.run_as_an_agent(id, &[]));

    // Assert
    let told = shell.as_an_agent(|app| StateRegistry::read(app, "quick-find.boxes")).unwrap_or_default();
    assert!(outcomes.iter().all(|outcome| !matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. })), "{outcomes:?}");
    assert!(!told.to_string().contains("gone"), "{told}");
    assert_eq!(box_of(&shell, "right")["matchCount"], 2, "the search of the user stays as it is");
}

/// Covers COMPARE-053: the matches in removed lines are marked in the text and in the scroll bar.
#[test]
fn quick_find_when_both_texts_are_in_one_editor_should_mark_removed_lines() {
    // Arrange
    let mut shell = compare_inline(EARLIER_WITH_REMOVED, NOW_WITH_REMOVED).expect("the comparison opens");
    let before = Marks::of(&mut shell);
    shell.run("edit.quick-find", &[]);

    // Act
    shell.find("gone");

    // Assert
    shell.settle();
    let marked = Marks::of(&mut shell);
    assert_eq!(marked.matches, before.matches + 2, "{marked:?}");
    assert!(marked.in_scroll_bar > before.in_scroll_bar, "{marked:?}");
}

/// Covers COMPARE-053 and COMPARE-055: with both texts in one editor, Find goes to a match that the summary folds, and what hid it is open then.
#[test]
fn find_next_when_the_summary_folds_the_match_should_open_what_hides_it() {
    // Arrange
    let lines = |changed: &str| (1..=40).map(|line| if line == 31 { format!("{changed}\n") } else { format!("line {line};\n") }).collect::<String>();
    let shell = compare_inline(&lines("before"), &lines("after")).expect("the comparison opens");
    shell.run("comparison.toggle-summary", &[]);
    shell.settle();
    let is_shown = || {
        shell.context.read(|app| {
            let comparison = active_document(app)?.view().clone().downcast::<ComparisonDocument>().ok()?;
            let editor = comparison.read(app).editor(ComparedSide::Right).read(app);
            let display = editor.model()?.outlining().display_map();
            Some((0..display.row_count()).any(|row| display.line_of_row(DisplayRow::new(row)).get() == 14))
        })
    };
    let before = is_shown();
    shell.run("edit.quick-find", &[]);
    shell.find("line 15;");

    // Act
    shell.run("quick-find.find-next", &[]);

    // Assert
    shell.settle();
    assert_eq!((before, is_shown()), (Some(false), Some(true)));
}
