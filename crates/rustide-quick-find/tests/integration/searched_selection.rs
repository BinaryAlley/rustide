//! Integration tests for searching in the selection (QUICKFIND-030, QUICKFIND-034). What the tests had to settle: `searchedRange` is `{ start, end }`, byte
//! offsets in the text as it is now. A click into the text ends the search in the selection, so the tests move the caret with the keys. How the searched area
//! looks is tested in [`crate::searched_area`].

use std::{cmp::Ordering, ops::Range};

use gpui::{Modifiers, Pixels, Point, point, px};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{SettingsRegistry, to_color};
use serde_json::{Value, json};

use crate::{
    find_box::window,
    marks::Marks,
    quick_find_shell::{CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell, SET_CHOICE},
    replace_shell::{QUICK_REPLACE, REDO, REPLACE_ALL, REPLACE_NEXT, UNDO},
};

/// The text of the document, with `cart` at 0, 7, 14, 21 and 28.
const SHOP: &str = "cart 1\ncart 2 cart 3\ncart 4\ncart 5\n";

/// The second and the third line, without the line break at the end.
const LINES: Range<usize> = 7..27;

/// The setting that makes the box begin with the selection.
const LIMIT_TO_SELECTION: &str = "find.limit-to-selection";

/// Returns a shell with the document [`SHOP`], where `cart` was searched for last and no box is open.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn searched_before() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.find("cart");
    shell.run(CLOSE, &[]);
    shell.focus_document();
    Ok(shell)
}

/// Returns a shell as [`searched_before`] does, where the box was opened while `selected` was selected.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened_over(selected: Range<usize>) -> Result<QuickFindShell, String> {
    let shell = searched_before()?;
    shell.select(selected);
    shell.run(QUICK_FIND, &[]);
    Ok(shell)
}

/// Moves the caret of the document with the keys `keys`.
fn move_caret(shell: &mut QuickFindShell, keys: &str) {
    shell.focus_document();
    shell.press(keys);
}

/// Returns the middle of the first mark in each line of the text with marks, from top to bottom.
fn marked_places(shell: &mut QuickFindShell) -> Vec<Point<Pixels>> {
    let color = to_color(Theme::dark().colors.find_match);
    window(shell).update(|drawn, _| {
        let scale = drawn.scale_factor();
        let quads = drawn.painted_quads();
        let marks = quads.iter().filter(|quad| quad.background.as_solid() == Some(color)).map(|quad| quad.bounds.center());
        let mut places: Vec<_> = marks.map(|center| point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale))).collect();
        places.sort_by(|left, right| (f32::from(left.y), f32::from(left.x)).partial_cmp(&(f32::from(right.y), f32::from(right.x))).unwrap_or(Ordering::Equal));
        places.dedup_by(|next, kept| (next.y - kept.y).abs() < px(1.0));
        places
    })
}

/// Returns the place of the box, where the searched area is, and the number of matches.
fn searched(shell: &QuickFindShell) -> [Value; 3] {
    let shown = shell.active_box();
    ["place", "searchedRange", "matchCount"].map(|field| shown.get(field).cloned().unwrap_or_default())
}

/// Returns what [`searched`] returns while the selection at `range` is searched and has `count` matches.
fn in_selection(range: &Range<usize>, count: usize) -> [Value; 3] {
    [json!("selection"), json!({ "start": range.start, "end": range.end }), json!(count)]
}

/// Returns what [`searched`] returns while the document is searched and has `count` matches.
fn in_document(count: usize) -> [Value; 3] {
    [json!("current-document"), Value::Null, json!(count)]
}

/// Covers QUICKFIND-030 and QUICKFIND-034: with several lines selected, Ctrl+F and Ctrl+H begin with Selection and the last text, whichever end has the
/// caret. With less they begin with the document. Opening selects nothing else.
#[test]
fn quick_find_when_several_lines_are_selected_should_search_in_them() {
    for command in [QUICK_FIND, QUICK_REPLACE] {
        for ((anchor, head), text, expected) in [
            ((7, 27), "cart", in_selection(&LINES, 3)),
            ((27, 7), "cart", in_selection(&LINES, 3)),
            ((7, 13), "cart 2", in_document(1)),
            ((15, 15), "cart", in_document(5)),
        ] {
            // Arrange
            let shell = searched_before().expect("the shell can be set up");
            shell.select(anchor..head);

            // Act
            shell.run(command, &[]);

            // Assert
            assert_eq!((&shell.active_box()["text"], searched(&shell)), (&json!(text), expected), "{command}, {anchor} to {head}");
            assert_eq!(shell.selection(), anchor.min(head)..anchor.max(head), "{command}, {anchor} to {head}");
        }
    }
}

/// Covers QUICKFIND-034: one whole line with its line break counts as one line. It is the search text with its indent and without the line break.
#[test]
fn quick_find_when_one_whole_line_is_selected_should_look_for_it_in_the_document() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart 1\n  cart 2\ncart 2\n").expect("the file opens");
    shell.select(7..16);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    assert_eq!((&shell.active_box()["text"], searched(&shell)), (&json!("  cart 2"), in_document(1)));
}

/// Covers QUICKFIND-034: a rectangle is searched as several lines are, with the last text. With several carets the place is the document.
#[test]
fn quick_find_when_there_are_several_selections_should_search_only_a_rectangle() {
    for (is_rectangle, expected) in [(true, "selection"), (false, "current-document")] {
        // Arrange
        let mut shell = searched_before().expect("the shell can be set up");
        if is_rectangle {
            move_caret(&mut shell, "ctrl-home");
            shell.press("shift-alt-down shift-alt-right shift-alt-right");
        } else {
            shell.select(LINES);
            shell.run("edit.insert-caret", &[("anchor", "30")]);
        }
        let caret_count = shell.caret_count();

        // Act
        shell.run(QUICK_FIND, &[]);

        // Assert
        assert!(caret_count >= 2, "rectangle: {is_rectangle}");
        let shown = shell.active_box();
        assert_eq!(shown["place"], expected, "rectangle: {is_rectangle}");
        assert_eq!(shown["searchedRange"].is_null(), !is_rectangle, "{shown}");
        assert!(!is_rectangle || shown["text"] == "cart", "{shown}");
    }
}

/// Covers QUICKFIND-034: in a rectangle only its columns are searched. The area goes from its first letter to its last one.
#[test]
fn find_next_when_a_rectangle_is_searched_should_stay_in_its_columns() {
    // Arrange
    let mut shell = searched_before().expect("the shell can be set up");
    move_caret(&mut shell, "ctrl-home");
    shell.press("shift-alt-down shift-alt-down shift-alt-right shift-alt-right shift-alt-right shift-alt-right");
    shell.run(QUICK_FIND, &[]);
    let before = searched(&shell);

    // Act
    let steps = [(); 4].map(|()| {
        shell.run(FIND_NEXT, &[]);
        shell.selection().start
    });

    // Assert
    assert_eq!(before, in_selection(&(0..25), 3), "the match beside the rectangle counts");
    assert_eq!((steps, searched(&shell)), ([0, 7, 21, 0], in_selection(&(0..25), 3)));
}

/// Covers QUICKFIND-030 and QUICKFIND-034: Selection is offered also for a part of one line. Chosen there, it begins and ends at the letters of the selection.
#[test]
fn set_choice_when_a_part_of_one_line_is_selected_should_search_in_it() {
    // Arrange
    let shell = opened_over(9..20).expect("the box opens");
    shell.choose("text", "cart");
    let before = searched(&shell);

    // Act
    shell.choose("place", "selection");

    // Assert
    assert_eq!((before, searched(&shell)), (in_document(5), in_selection(&(9..20), 1)));
}

/// Covers QUICKFIND-030 and QUICKFIND-040: with the setting off the box begins with the document, and Selection can still be chosen.
#[test]
fn quick_find_when_the_setting_is_off_should_only_offer_the_selection() {
    // Arrange
    let shell = searched_before().expect("the shell can be set up");
    let registered = shell.context.read(SettingsRegistry::settings);
    shell.choose_setting(LIMIT_TO_SELECTION, Value::Bool(false));
    shell.select(LINES);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    assert!(registered.iter().any(|(name, description)| *name == LIMIT_TO_SELECTION && !description.trim().is_empty()), "{registered:?}");
    assert_eq!(searched(&shell)[..2], in_document(0)[..2]);
    shell.choose("text", "cart");
    shell.choose("place", "selection");
    assert_eq!(searched(&shell), in_selection(&LINES, 3));
}

/// Covers QUICKFIND-013, QUICKFIND-014 and QUICKFIND-034: only matches that are wholly inside count and are marked, in the text and in the scroll bar.
#[test]
fn matches_when_the_selection_cuts_some_should_only_count_those_wholly_inside() {
    // Arrange
    let mut shell = opened_over(2..23).expect("the box opens");
    let inside = (searched(&shell), shell.active_box()["numberText"].clone(), Marks::of(&mut shell));

    // Act
    shell.choose("place", "current-document");

    // Assert
    let outside = Marks::of(&mut shell);
    assert_eq!((inside.0, inside.1), (in_selection(&(2..23), 2), json!("2 matches")));
    assert_eq!((searched(&shell), outside.matches), (in_document(5), inside.2.matches + 3), "{:?}, {outside:?}", inside.2);
}

/// Covers QUICKFIND-019 and QUICKFIND-034: the edges of the selection are neither ends of lines nor edges of words.
#[test]
fn expressions_when_the_selection_is_searched_should_still_mean_the_lines() {
    for (selected, text, option, count) in [
        (14..27, "^cart", "useRegularExpressions", 1),
        (7..27, r"\d$", "useRegularExpressions", 2),
        (7..25, "cart$", "useRegularExpressions", 0),
        (1..13, "art", "matchWholeWord", 0),
        (0..20, "cart", "matchWholeWord", 3),
    ] {
        // Arrange
        let shell = opened_over(selected.clone()).expect("the box opens");

        // Act
        shell.choose(option, "true");
        shell.choose("text", text);

        // Assert
        assert_eq!(searched(&shell), in_selection(&selected, count), "{text} in {selected:?}");
    }
}

/// Covers QUICKFIND-011 and QUICKFIND-034: the first step after Ctrl+F goes to the first match inside, or backwards to the last one, without beginning again,
/// whichever end of the selection has the caret.
#[test]
fn find_next_when_the_box_was_just_opened_should_begin_at_the_edge_of_the_selection() {
    for (anchor, head) in [(7, 27), (27, 7)] {
        for (command, start) in [(FIND_NEXT, 7), (FIND_PREVIOUS, 21)] {
            // Arrange
            let shell = opened_over(anchor..head).expect("the box opens");
            shell.clear_status();

            // Act
            shell.run(command, &[]);

            // Assert
            assert_eq!(shell.selection(), start..start + 4, "{command}, {anchor} to {head}");
            assert!(!shell.status().contains("began again"), "{command}, {anchor} to {head}: {}", shell.status());
            assert_eq!(searched(&shell), in_selection(&LINES, 3), "{command}, {anchor} to {head}");
        }
    }
}

/// Covers QUICKFIND-011 and QUICKFIND-034: the steps stay inside and begin again at its other end, which the status bar says. The area stays, whatever is
/// selected by them.
#[test]
fn find_next_when_the_selection_is_searched_should_stay_inside() {
    for (command, starts) in [(FIND_NEXT, [7, 14, 21, 7]), (FIND_PREVIOUS, [21, 14, 7, 21])] {
        // Arrange
        let mut shell = opened_over(LINES).expect("the box opens");
        move_caret(&mut shell, if command == FIND_NEXT { "ctrl-home" } else { "ctrl-end" });

        for (number, start) in starts.into_iter().enumerate() {
            shell.clear_status();

            // Act
            shell.run(command, &[]);

            // Assert
            assert_eq!(shell.selection(), start..start + 4, "{command}, step {number}");
            assert_eq!(shell.status().contains("began again"), number == 3, "{command}, step {number}: {}", shell.status());
            assert_eq!(searched(&shell), in_selection(&LINES, 3), "{command}, step {number}");
        }
    }
}

/// Covers QUICKFIND-034: a caret outside is no reason to leave the area. The next match is the first one behind it, or after beginning again.
#[test]
fn find_next_when_the_caret_is_outside_should_go_into_the_searched_area() {
    for (caret, command, start, begins_again) in
        [("ctrl-home", FIND_NEXT, 7, false), ("ctrl-end", FIND_NEXT, 7, true), ("ctrl-end", FIND_PREVIOUS, 21, false), ("ctrl-home", FIND_PREVIOUS, 21, true)]
    {
        // Arrange
        let mut shell = opened_over(LINES).expect("the box opens");
        move_caret(&mut shell, caret);
        shell.clear_status();

        // Act
        shell.run(command, &[]);

        // Assert
        assert_eq!(shell.selection(), start..start + 4, "{command} from {caret}");
        assert_eq!(shell.status().contains("began again"), begins_again, "{command} from {caret}: {}", shell.status());
        assert_eq!(searched(&shell), in_selection(&LINES, 3), "{command} from {caret}");
    }
}

/// Covers QUICKFIND-018 and QUICKFIND-034: the area moves with its text, and what is typed inside belongs to it.
#[test]
fn insert_text_when_the_selection_is_searched_should_move_and_grow_the_area() {
    for (keys, expected) in [
        ("ctrl-home", in_selection(&(12..32), 3)),
        ("ctrl-home down right right right right right right", in_selection(&(7..32), 4)),
        ("ctrl-end", in_selection(&LINES, 3)),
    ] {
        // Arrange
        let mut shell = opened_over(LINES).expect("the box opens");
        move_caret(&mut shell, keys);

        // Act
        shell.run("editor.insert-text", &[("text", " cart")]);

        // Assert
        assert_eq!(searched(&shell), expected, "typed after {keys}: {:?}", shell.text());
    }
}

/// Covers QUICKFIND-034: when nothing is left of the area, the document is searched.
#[test]
fn delete_when_nothing_is_left_of_the_searched_area_should_search_the_document() {
    // Arrange
    let shell = opened_over(LINES).expect("the box opens");
    shell.focus_document();

    // Act
    shell.run("edit.delete", &[]);

    // Assert
    assert_eq!((shell.text().as_str(), shell.active_box()["isOpen"].clone()), ("cart 1\n\ncart 5\n", json!(true)));
    assert_eq!(searched(&shell), in_document(2));
}

/// Covers QUICKFIND-030 and QUICKFIND-034: closing the box or choosing another place ends it, and a box that opens then begins with the document. Selection can
/// be chosen only while something is selected.
#[test]
fn place_when_the_searched_selection_is_given_up_should_be_the_document() {
    for closes in [true, false] {
        // Arrange
        let mut shell = opened_over(LINES).expect("the box opens");
        let before = searched(&shell);

        // Act
        if closes {
            shell.run(CLOSE, &[]);
            move_caret(&mut shell, "ctrl-home");
            shell.run(QUICK_FIND, &[]);
        } else {
            move_caret(&mut shell, "ctrl-home");
            shell.choose("place", "current-document");
        }

        // Assert
        assert_eq!((before, searched(&shell)), (in_selection(&LINES, 3), in_document(5)), "closed: {closes}");
        let refused = shell.run(SET_CHOICE, &[("choice", "place"), ("value", "selection")]);
        assert!(matches!(refused, CommandOutcome::Failed { .. }), "closed: {closes}: {refused:?}");
        assert_eq!(searched(&shell), in_document(5), "closed: {closes}");
    }
}

/// Covers QUICKFIND-034: a click into the text ends it, inside the area too, and puts the caret there.
#[test]
fn click_when_the_selection_is_searched_should_search_the_document() {
    for (lines_up, place) in [(0.0, 7..11), (1.0, 0..4)] {
        // Arrange
        let mut shell = opened_over(LINES).expect("the box opens");
        assert_eq!(searched(&shell), in_selection(&LINES, 3));
        let marks = marked_places(&mut shell);
        assert_eq!(marks.len(), 2, "{marks:?}");
        let target = marks[0] - point(px(0.0), (marks[1].y - marks[0].y) * lines_up);

        // Act
        window(&mut shell).simulate_click(target, Modifiers::none());
        shell.settle();

        // Assert
        let caret = shell.selection();
        assert!(caret.is_empty() && place.contains(&caret.start), "the caret is at {caret:?} and not in {place:?}");
        assert_eq!(searched(&shell), in_document(5), "{place:?}");
    }
}

/// Covers QUICKFIND-034: Ctrl+F while a match inside is selected ends it too. The match is the search text then, with its own capitals.
#[test]
fn quick_find_when_a_match_is_selected_should_look_for_it_in_the_document() {
    // Arrange
    let shell = opened_over(LINES).expect("the box opens");
    shell.choose("text", "CART");
    shell.run(FIND_NEXT, &[]);
    let before = (shell.selection(), searched(&shell));

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    assert_eq!(before, (7..11, in_selection(&LINES, 3)));
    assert_eq!((&shell.active_box()["text"], searched(&shell)), (&json!("cart"), in_document(5)));
}

/// Covers QUICKFIND-034: Ctrl+F with another selection takes that instead: several lines become the area, with the last text, and a part of one line is a
/// text for the document.
#[test]
fn quick_find_when_something_else_is_selected_should_begin_anew() {
    for (selected, text, expected) in [(21..34, "cart", in_selection(&(21..34), 2)), (28..34, "cart 5", in_document(1))] {
        // Arrange
        let shell = opened_over(LINES).expect("the box opens");
        shell.select(selected.clone());

        // Act
        shell.run(QUICK_FIND, &[]);

        // Assert
        assert_eq!((&shell.active_box()["text"], searched(&shell)), (&json!(text), expected), "{selected:?}");
    }
}

/// Covers QUICKFIND-021 and QUICKFIND-034: Replace All stays inside, the area takes over the new texts, also at its edges, and Undo brings both back.
#[test]
fn replace_all_when_the_selection_is_searched_should_replace_only_there() {
    for (new_text, replaced, range) in [("wagon", "cart 1\nwagon 2 wagon 3\nwagon 4\ncart 5\n", 7..30), ("", "cart 1\n 2  3\n 4\ncart 5\n", 7..15)] {
        // Arrange
        let shell = opened_over(LINES).expect("the box opens");
        shell.choose("isReplaceShown", "true");
        shell.choose("newText", new_text);

        // Act
        shell.run(REPLACE_ALL, &[]);

        // Assert
        assert_eq!((shell.text().as_str(), shell.status().as_str()), (replaced, "3 matches were replaced."), "{new_text:?}");
        assert_eq!(searched(&shell), in_selection(&range, 0), "{new_text:?}");
        shell.focus_document();
        shell.run(UNDO, &[]);
        assert_eq!((shell.text().as_str(), searched(&shell)), (SHOP, in_selection(&LINES, 3)), "{new_text:?}");
        shell.run(REDO, &[]);
        assert_eq!((shell.text().as_str(), searched(&shell)), (replaced, in_selection(&range, 0)), "{new_text:?}");
    }
}

/// Covers QUICKFIND-020 and QUICKFIND-034: Replace Next goes from match to match inside until there is none left there.
#[test]
fn replace_next_when_the_selection_is_searched_should_replace_only_there() {
    // Arrange
    let mut shell = opened_over(LINES).expect("the box opens");
    move_caret(&mut shell, "ctrl-home");
    shell.choose("isReplaceShown", "true");
    shell.choose("newText", "bag");

    // Act
    for _ in 0..6 {
        shell.run(REPLACE_NEXT, &[]);
    }

    // Assert
    assert_eq!(shell.text(), "cart 1\nbag 2 bag 3\nbag 4\ncart 5\n");
    assert_eq!(searched(&shell), in_selection(&(7..24), 0));
}

/// Covers QUICKFIND-034 and QUICKFIND-042: an agent searches the document, not the selection of the user, and leaves the box of the user alone.
#[test]
fn find_next_when_an_agent_runs_it_should_search_the_whole_document() {
    // Arrange
    let shell = opened_over(LINES).expect("the box opens");
    let before = shell.box_of_the_user();

    // Act
    shell.run_as_an_agent(FIND_NEXT, &[("text", "cart 5")]);

    // Assert
    assert_eq!(shell.selection(), 28..34);
    let after = shell.box_of_the_user();
    assert_eq!(
        ["isOpen", "text", "place", "searchedRange", "matchCount"].map(|field| (&after[field], &before[field])).map(|(now, then)| now == then),
        [true; 5]
    );
    assert_eq!(searched(&shell), in_selection(&LINES, 3));
}

/// Covers QUICKFIND-034: when Replace All leaves nothing of the area, the place is the document.
#[test]
fn replace_all_when_nothing_is_left_of_the_searched_area_should_search_the_document() {
    // Arrange
    let shell = opened_over(7..11).expect("the box opens");
    for (choice, value) in [("place", "selection"), ("isReplaceShown", "true"), ("newText", "")] {
        shell.choose(choice, value);
    }
    let before = searched(&shell);

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(before, in_selection(&(7..11), 1));
    assert_eq!(shell.text(), "cart 1\n 2 cart 3\ncart 4\ncart 5\n");
    assert_eq!(searched(&shell), in_document(4));
}
