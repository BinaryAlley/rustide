//! Integration tests for the list of places where Quick Find searches (QUICKFIND-030, QUICKFIND-043, QUICKFIND-052; AGENTS.md rule 30). Which places there are
//! with a solution, and that they are searched, is tested in `rustide`, where Find in Files is.
//!
//! These tests leave the current block out, whose place depends on the caret, and compare the rows with the state.

use std::ops::Range;

use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    find_box::{PLACE, PLACE_LIST, bounds_of, click, is_drawn, is_same_place, place_row, red_place_row, register_find_in_files},
    quick_find_shell::{CLOSE, QUICK_FIND, QuickFindShell},
};

/// The names of the places, in the order of the list. The current block, which comes first, is not among them.
const NAMES: [&str; 5] = ["selection", "current-document", "all-open-documents", "current-project", "entire-solution"];

/// Returns a shell with a document of several lines in which `selected` is selected, where Find in Files is there and the box is open.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(selected: Range<usize>) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    register_find_in_files(&shell).map_err(|error| error.to_string())?;
    shell.open("Shop.txt", "cart one\ncart two\n")?;
    shell.select(selected);
    shell.run(QUICK_FIND, &[]);
    Ok(shell)
}

/// Returns the names in the entry `shown` of the state, and whether each is implemented.
fn named(shown: &Value) -> Vec<(String, bool)> {
    let read = |place: &Value| {
        let name = place.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        (name, place.get("isImplemented") == Some(&Value::Bool(true)))
    };
    shown.get("places").and_then(Value::as_array).into_iter().flatten().map(read).collect()
}

/// Returns the places of [`NAMES`] in the entry `shown` of the state, in its order.
fn known(shown: &Value) -> Vec<String> {
    named(shown).into_iter().map(|(name, _)| name).filter(|name| NAMES.contains(&name.as_str())).collect()
}

/// Covers QUICKFIND-030, QUICKFIND-035 and QUICKFIND-043: the state names the places in their order and says which of them work. The document is the place.
#[test]
fn boxes_state_when_the_box_is_open_should_name_the_places_and_what_works() {
    // Arrange
    let shell = opened(0..0).expect("the box opens");

    // Act
    let shown = shell.active_box();

    // Assert
    let ordered = NAMES.into_iter().filter(|name| known(&shown).iter().any(|place| place == name)).collect::<Vec<_>>();
    assert_eq!(known(&shown), ordered, "{shown}");
    for name in ["current-document", "all-open-documents"] {
        assert!(named(&shown).contains(&(name.to_owned(), true)), "{name}: {shown}");
    }
    assert_eq!(shown["place"], "current-document");
}

/// Covers QUICKFIND-030: Selection stands before the document while several lines are selected, and is not there with only a caret.
#[test]
fn boxes_state_when_several_lines_are_selected_should_name_the_selection_first() {
    for (selected, expected) in [(2..12, &["selection", "current-document"][..]), (4..4, &["current-document"])] {
        // Arrange
        let shell = opened(selected.clone()).expect("the box opens");

        // Act
        let names = known(&shell.active_box());

        // Assert
        assert_eq!(names.get(..expected.len()).map(<[String]>::to_vec), Some(expected.iter().map(|name| (*name).to_owned()).collect()), "{selected:?}");
        assert_eq!(names.iter().filter(|name| *name == "selection").count(), expected.len() - 1, "{selected:?}");
    }
}

/// Covers QUICKFIND-030 and AGENTS.md rule 60: places with several files are only offered with Find in Files, which searches them.
#[test]
fn boxes_state_when_find_in_files_is_missing_should_name_the_document_alone() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    click(&mut shell, PLACE);

    // Assert
    let row_count = named(&shell.active_box()).len();
    assert_eq!(known(&shell.active_box()), ["current-document"]);
    assert_eq!([row_count - 1, row_count].map(|row| is_drawn(&mut shell, place_row(row))), [true, false]);
}

/// Covers QUICKFIND-030 and QUICKFIND-052: the list begins at the lower edge of its control and at its left edge, and is wide enough for its row for each
/// place. Those that do nothing yet, and no others, are red as soon as it opens.
#[test]
fn place_list_when_opened_should_show_every_place_and_mark_what_does_nothing_yet() {
    // Arrange
    let mut shell = opened(0..0).expect("the box opens");
    let places = named(&shell.active_box());

    // Act
    click(&mut shell, PLACE);

    // Assert
    let (list, place) = (bounds_of(&mut shell, PLACE_LIST), bounds_of(&mut shell, PLACE));
    assert!(is_same_place(list.left(), place.left()) && is_same_place(list.top(), place.bottom()), "{list:?} below {place:?}");
    let rows: Vec<_> = (0..places.len()).map(|row| bounds_of(&mut shell, place_row(row))).collect();
    assert!(rows.len() >= 2 && rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "{rows:?}");
    assert!(rows.iter().all(|row| row.left() >= list.left() && row.right() <= list.right()), "{rows:?} in {list:?}");
    for (row, (name, is_implemented)) in places.iter().enumerate() {
        assert_eq!(is_drawn(&mut shell, red_place_row(row)), !is_implemented, "{name}");
    }
    assert!(!is_drawn(&mut shell, place_row(places.len())));
}

/// Covers QUICKFIND-030 and AGENTS.md rule 30: a click on a place that works chooses it, and one on a place that does nothing yet changes nothing.
#[test]
fn place_list_when_a_place_is_clicked_should_choose_only_one_that_works() {
    let places = named(&opened(0..0).expect("the box opens").active_box());
    for (row, (name, is_implemented)) in places.into_iter().enumerate() {
        // Arrange
        let mut shell = opened(0..0).expect("the box opens");
        let before = shell.active_box();
        click(&mut shell, PLACE);

        // Act
        click(&mut shell, place_row(row));

        // Assert
        let after = shell.active_box();
        assert_eq!((&before["matchCount"], &after["matchCount"]), (&json!(2), &json!(2)), "{name}");
        assert_eq!(after["place"], if is_implemented { json!(name) } else { before["place"].clone() }, "{name}");
        assert_eq!((&after["text"], &after["openList"], shell.selection()), (&before["text"], &Value::Null, 0..0), "{name}");
    }
}

/// Covers QUICKFIND-030: the place that was chosen last is there when Rustide goes on, but after a restart it is the document.
#[test]
fn place_when_rustide_is_started_again_should_be_the_document() {
    // Arrange
    let settings = TempDir::new().expect("the folder can be made");
    let opened_again = || {
        let shell = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
        register_find_in_files(&shell).expect("the commands are free");
        shell.open("Shop.txt", "cart one\ncart two\n").expect("the file opens");
        shell.run(QUICK_FIND, &[]);
        shell
    };
    let shell = opened_again();
    shell.choose("text", "cart");
    shell.choose("place", "all-open-documents");
    shell.run(CLOSE, &[]);
    shell.run(QUICK_FIND, &[]);
    let before = shell.active_box();
    shell.quit();

    // Act
    let after = opened_again().active_box();

    // Assert
    assert_eq!([&before["place"], &after["place"]], ["all-open-documents", "current-document"]);
    assert_eq!(after["text"], "cart", "the settings were not kept");
}
