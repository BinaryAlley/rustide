//! Integration tests for where Quick Find searches: the list is there, and all places but the document are of a later stage (QUICKFIND-030, QUICKFIND-043,
//! QUICKFIND-052; AGENTS.md rule 30).

use std::ops::Range;

use serde_json::{Value, json};

use crate::{
    find_box::{PLACE, PLACE_LIST, bounds_of, click, is_drawn, is_same_place, place_row, red_place_row, register_find_in_files},
    quick_find_shell::{QUICK_FIND, QuickFindShell},
};

/// The names of the places in the order of the list.
const NAMES: [&str; 4] = ["current-document", "all-open-documents", "current-project", "entire-solution"];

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

/// Returns the names in `places` and whether each is implemented.
fn named(places: &Value) -> Vec<(String, bool)> {
    let read = |place: &Value| {
        let name = place.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
        (name, place.get("isImplemented") == Some(&Value::Bool(true)))
    };
    places.as_array().into_iter().flatten().map(read).collect()
}

/// Covers QUICKFIND-030 and QUICKFIND-043: the state names the places in their order and says which of them do nothing yet. The document is the place.
#[test]
fn boxes_state_when_the_box_is_open_should_name_the_places_and_what_works() {
    // Arrange
    let shell = opened(0..0).expect("the box opens");

    // Act
    let shown = shell.active_box();

    // Assert
    assert_eq!(named(&shown["places"]), NAMES.map(|name| (name.to_owned(), name == "current-document")), "{shown}");
    assert_eq!(shown["place"], "current-document");
}

/// Covers QUICKFIND-030: Selection stands before the others while several lines are selected.
#[test]
fn boxes_state_when_several_lines_are_selected_should_name_the_selection_first() {
    for (selected, has_selection) in [(2..12, true), (0..4, false)] {
        // Arrange
        let shell = opened(selected.clone()).expect("the box opens");

        // Act
        let names: Vec<String> = named(&shell.active_box()["places"]).into_iter().map(|(name, _)| name).collect();

        // Assert
        let expected: Vec<&str> = has_selection.then_some("selection").into_iter().chain(NAMES).collect();
        assert_eq!(names, expected, "{selected:?}");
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
    assert_eq!(named(&shell.active_box()["places"]), [("current-document".to_owned(), true)]);
    assert_eq!([0, 1].map(|row| is_drawn(&mut shell, place_row(row))), [true, false]);
}

/// Covers QUICKFIND-030 and QUICKFIND-052: the list is as wide as its control and begins at its lower edge, with a row for each place. Those that do nothing
/// yet are red as soon as it opens.
#[test]
fn place_list_when_opened_should_show_every_place_and_mark_what_does_nothing_yet() {
    // Arrange
    let mut shell = opened(0..0).expect("the box opens");

    // Act
    click(&mut shell, PLACE);

    // Assert
    let (list, place) = (bounds_of(&mut shell, PLACE_LIST), bounds_of(&mut shell, PLACE));
    assert!(is_same_place(list.left(), place.left()) && is_same_place(list.size.width, place.size.width), "{list:?} below {place:?}");
    assert!(is_same_place(list.top(), place.bottom()), "{list:?} below {place:?}");
    let rows = [0, 1, 2, 3].map(|row| bounds_of(&mut shell, place_row(row)));
    assert!(rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "{rows:?}");
    assert_eq!([0, 1, 2, 3].map(|row| is_drawn(&mut shell, red_place_row(row))), [false, true, true, true]);
    assert!(!is_drawn(&mut shell, place_row(4)));
}

/// Covers QUICKFIND-030 and AGENTS.md rule 30: a click on a place that does nothing yet changes nothing, and one on the document keeps it.
#[test]
fn place_list_when_a_place_is_clicked_should_stay_with_the_document() {
    for row in 0..4 {
        // Arrange
        let mut shell = opened(0..0).expect("the box opens");
        let before = shell.active_box();
        click(&mut shell, PLACE);

        // Act
        click(&mut shell, place_row(row));

        // Assert
        assert_eq!(before["matchCount"], json!(2));
        assert_eq!(shell.active_box(), before, "row {row}");
    }
}
