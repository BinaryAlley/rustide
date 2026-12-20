//! Integration tests for typing into the box Look in of the window "Find and Replace" (FINDFILES-082). What the tests had to settle: the arrow of the box is
//! called as that of File types, `lookInText` in the state of the window is the text in the box, and `message` is the line under this box too. A click into
//! the box opens its list, so the tests close that with Esc before they click something else.

use gpui::{Bounds, Hsla, Pixels, Quad, VisualTestContext, px};
use rustide_find_in_files::FIND_WINDOW;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FIND_PREVIOUS, SEARCH, found_files, refusal, shop, value_at},
    folders::{CHOOSE_FOLDERS, look_in},
    window_keys::tab_to,
    window_shell::{LOOK_IN_BOX, MODIFY, SET_CHOICE, WindowShell, bounds_of, button, click, list_row, press, type_text},
};

/// The places with their labels, without the path behind "Current directory".
const PLACES: [(&str, &str); 5] = [
    ("entire-solution", "Entire solution"),
    ("current-project", "Current project"),
    ("current-directory", "Current directory"),
    ("all-open-documents", "All open documents"),
    ("current-document", "Current document"),
];

/// The debug selector of the arrow that opens the list.
const LOOK_IN_LIST_BUTTON: &str = "find-window-look-in-list-button";

/// The debug selector of the line that says what is wrong.
const MESSAGE: &str = "find-window-message";

/// Returns the shell with the solution of [`shop`] and one document open, and the window "Find and Replace" with `Total` as the search text.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut find_window = windows.open_find_window();
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "Total");
    Ok((windows, find_window, files))
}

/// Clicks into the box, types `text` in place of all that is in it, and closes the list.
fn write(find_window: &mut VisualTestContext, text: &str) {
    click(find_window, LOOK_IN_BOX);
    press(find_window, "ctrl-a backspace");
    if !text.is_empty() {
        type_text(find_window, text);
    }
    press(find_window, "escape");
}

/// Returns where the window says that it looks, and the text in the box.
fn shown(windows: &WindowShell) -> [Value; 2] {
    ["lookIn", "lookInText"].map(|field| windows.find_window(field))
}

/// Returns whether the buttons that search can be used.
fn enabled(windows: &WindowShell) -> [Value; 3] {
    [FIND_PREVIOUS, FIND_NEXT, FIND_ALL].map(|command| value_at(&windows.control(command), "/isEnabled").clone())
}

/// Returns the colors of the borders that are drawn around the whole box.
fn border_colors(find_window: &mut VisualTestContext) -> Vec<Hsla> {
    let place: Bounds<Pixels> = bounds_of(find_window, LOOK_IN_BOX);
    let (quads, scale): (Vec<Quad>, f32) = find_window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let around = place.scale(scale);
    // With square corners gpui paints a border as strips in its color, which have no widths.
    let is_painted = |quad: &Quad| quad.border_widths.top.as_f32() > 0.0 || quad.background.as_solid() == Some(quad.border_color);
    let is_border = |quad: &&Quad| is_painted(quad) && (quad.bounds.size.width.as_f32() - around.size.width.as_f32()).abs() < 3.0;
    quads.iter().filter(is_border).filter(|quad| quad.bounds.intersects(&around)).map(|quad| quad.border_color).collect()
}

/// Covers FINDFILES-082: a place is shown by its label, whoever chose it, and "Current directory" with the folder of the active document.
#[test]
fn look_in_text_when_a_place_is_chosen_should_be_its_label() {
    // Arrange
    let (windows, _find_window, files) = opened().expect("the shell can be set up");

    for (place, label) in PLACES {
        // Act
        windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", place)]);

        // Assert
        let [look_in, text] = shown(&windows);
        let is_labelled = if place == "current-directory" {
            let folder = files.path("Shop/App").display().to_string();
            text.as_str().is_some_and(|written| written.starts_with(label) && written.contains(&folder))
        } else {
            text == label
        };
        assert!(look_in == place && is_labelled, "{place}: {look_in}, {text}");
    }
}

/// Covers FINDFILES-079 and FINDFILES-082: a click into the box selects its whole text and opens the list at once. Tab selects the text too. Typing takes its
/// place.
#[test]
fn look_in_box_when_it_gets_the_focus_should_have_its_text_selected() {
    for (reaches_it_with_tab, expected_list) in [(false, json!("lookIn")), (true, Value::Null)] {
        // Arrange
        let (windows, mut find_window, files) = opened().expect("the shell can be set up");
        let folder = look_in(&files, &["Outside"]);

        // Act
        if reaches_it_with_tab {
            tab_to(&windows, &mut find_window, "lookIn");
        } else {
            click(&mut find_window, LOOK_IN_BOX);
        }
        let opened = ["focusedControl", "openList"].map(|field| windows.find_window(field));
        type_text(&mut find_window, &folder);

        // Assert
        assert_eq!(opened, [json!("lookIn"), expected_list], "with Tab: {reaches_it_with_tab}");
        assert_eq!(shown(&windows), [json!(folder), json!(folder)], "with Tab: {reaches_it_with_tab}");
    }
}

/// Covers FINDFILES-082: the first row that begins with what was typed, in any case, completes it. The rest is selected, so that one Backspace takes it away
/// and the next letter goes on. The list stays open, and Tab takes its marked row.
#[test]
fn look_in_when_the_beginning_of_a_row_is_typed_should_complete_it() {
    for (typed, place) in [
        ("e", "entire-solution"),
        ("Cur", "current-project"),
        ("current d", "current-directory"),
        ("CURRENT DO", "current-document"),
        ("al", "all-open-documents"),
    ] {
        // Arrange
        let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
        let label = PLACES.iter().find(|(name, _)| *name == place).map_or("", |(_, label)| *label);
        click(&mut find_window, LOOK_IN_BOX);

        // Act
        type_text(&mut find_window, typed);

        // Assert
        let [look_in, text] = shown(&windows);
        let completed = text.as_str().unwrap_or_default().to_lowercase();
        assert!(look_in == place && completed.starts_with(&label.to_lowercase()), "{typed}: {look_in}, {text}");
        assert_eq!(windows.find_window("openList"), "lookIn", "{typed}");
        press(&mut find_window, "backspace");
        let left = windows.find_window("lookInText");
        assert!(left.as_str().is_some_and(|left| left.eq_ignore_ascii_case(typed)), "{typed}: {left} is left after Backspace");
        press(&mut find_window, "ctrl-a");
        type_text(&mut find_window, typed);
        press(&mut find_window, "tab");
        let after_tab = ["lookIn", "openList"].map(|field| windows.find_window(field));
        assert_eq!(after_tab, [json!(place), Value::Null], "{typed}: Tab does not take the marked row");
        assert_ne!(windows.find_window("focusedControl"), "lookIn", "{typed}");
    }
}

/// Covers FINDFILES-081 and FINDFILES-082: the folders of an earlier search complete what is typed too, several of them as the one row that they are.
#[test]
fn look_in_when_the_beginning_of_earlier_folders_is_typed_should_complete_them() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let earlier = look_in(&files, &["Outside", "Shop/Library"]);
    windows.shell.find("Total", &[("lookIn", &earlier)]);
    windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", "entire-solution")]);
    let beginning: String = earlier.chars().take(look_in(&files, &["Out"]).chars().count()).collect();
    click(&mut find_window, LOOK_IN_BOX);

    // Act
    type_text(&mut find_window, &beginning);

    // Assert
    assert_eq!(shown(&windows), [json!(earlier), json!(earlier)], "after {beginning}");
    press(&mut find_window, "backspace");
    assert_eq!(windows.find_window("lookInText"), beginning);
}

/// Covers FINDFILES-082: the list is as wide as its longest row, so it grows with the folders in it, as far as the window goes.
#[test]
fn look_in_list_when_a_row_is_longer_than_the_box_should_be_as_wide_as_the_row() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut find_window = windows.open_find_window();
    let width_of_list = |opened_window: &mut VisualTestContext| {
        click(opened_window, LOOK_IN_LIST_BUTTON);
        let list = bounds_of(opened_window, "menu-0");
        press(opened_window, "escape");
        list.size.width
    };
    let at_first = width_of_list(&mut find_window);
    let around = bounds_of(&mut find_window, LOOK_IN_BOX);

    // Act
    windows.shell.find("Total", &[("lookIn", &look_in(&files, &["Outside", "Shop/Library", "Shop/App/Models", "Shop/docs"]))]);
    find_window.run_until_parked();

    // Assert
    let with_folders = width_of_list(&mut find_window);
    let room = find_window.update(|drawn, _| drawn.viewport_size()).width - around.left();
    assert!(with_folders > at_first && with_folders > around.size.width && with_folders <= room, "{at_first:?}, {with_folders:?}, {around:?}, {room:?}");
}

/// Covers FINDFILES-010 and FINDFILES-082: Include subfolders shows as soon as a folder is typed, and goes away with a place that has none.
#[test]
fn include_subfolders_when_a_folder_is_typed_should_show_at_once() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    write(&mut find_window, "Entire solution");
    let with_a_place = windows.control("includeSubfolders");

    // Act
    write(&mut find_window, &look_in(&files, &["Outside"]));

    // Assert
    let with_a_folder = windows.control("includeSubfolders");
    assert_eq!((with_a_place, &with_a_folder["isChecked"], &with_a_folder["isEnabled"]), (Value::Null, &json!(true), &json!(true)));
}

/// Covers FINDFILES-082: while the box is empty, the buttons that search are disabled and Enter does nothing.
#[test]
fn enter_when_look_in_is_empty_should_do_nothing() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    write(&mut find_window, "");
    let before = (enabled(&windows), windows.shell.results());

    // Act
    press(&mut find_window, "enter");
    windows.shell.settle();

    // Assert
    assert_eq!(before.0, [false; 3].map(Value::from));
    assert_eq!((windows.is_open(FIND_WINDOW), windows.shell.results()), (true, before.1));
    assert_eq!(shown(&windows)[1], "");
}

/// Covers FINDFILES-006, FINDFILES-081 and FINDFILES-082: typed folders are the choice at once, and Enter there finds in them. They can be changed and deleted
/// in the box.
#[test]
fn enter_when_folders_were_typed_should_find_all_in_them() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let [outside, library] = ["Outside", "Shop/Library"].map(|name| look_in(&files, &[name]));
    write(&mut find_window, &outside);
    let after_one = (shown(&windows), enabled(&windows), value_at(&windows.shell.state(SEARCH), "/lookIn").clone());
    click(&mut find_window, LOOK_IN_BOX);
    press(&mut find_window, "end");
    type_text(&mut find_window, &format!("; {library}x"));
    press(&mut find_window, "backspace escape");
    let both = format!("{outside}; {library}");
    let after_two = shown(&windows);

    // Act
    press(&mut find_window, "enter");
    windows.shell.settle();

    // Assert
    assert_eq!(after_one, ([json!(outside), json!(outside)], [true; 3].map(Value::from), json!(outside)));
    assert_eq!(after_two, [json!(both), json!(both)]);
    let results = windows.shell.results();
    assert_eq!(found_files(&results), ["Loose.txt", "Open.txt", "Price.cs", "Shared.cs"]);
    assert_eq!(results["search"]["lookIn"], both);
    assert!(!windows.is_open(FIND_WINDOW), "Find All closes the floating window");
}

/// Covers FINDFILES-082: the label of a place stands for it, in any case and without the path of the directory, which the box may put in.
#[test]
fn look_in_when_the_label_of_a_place_is_typed_should_be_that_place() {
    for (place, label) in PLACES {
        for typed in [label.to_owned(), label.to_uppercase(), label.to_lowercase()] {
            // Arrange
            let (windows, mut find_window, files) = opened().expect("the shell can be set up");
            windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", &look_in(&files, &["Outside"]))]);

            // Act
            write(&mut find_window, &typed);

            // Assert
            let [look_in, text] = shown(&windows);
            let is_kept = text.as_str().is_some_and(|text| text.to_lowercase().starts_with(&typed.to_lowercase()));
            assert!(look_in == place && is_kept, "{typed}: {look_in}, {text}");
            assert_eq!((windows.find_window("message"), enabled(&windows)), (Value::Null, [true; 3].map(Value::from)), "{typed}");
            click(&mut find_window, button(FIND_ALL));
            windows.shell.settle();
            assert_eq!(windows.shell.results()["search"]["lookIn"], place, "{typed}");
        }
    }
}

/// Covers FINDFILES-017, FINDFILES-081 and FINDFILES-082: a text that is neither a place nor a folder by its whole path, and an empty box, look wrong, a line
/// says what is wrong, and nothing can be searched, also by the command. A good text takes all of that away.
#[test]
fn look_in_when_the_text_is_neither_a_place_nor_a_folder_should_be_refused() {
    let files_for_paths = shop();
    let good = look_in(&files_for_paths, &["Outside"]);
    for wrong in ["", " ", ";", "Entirely", "Entire solutions", "Shop/App", &format!("{good};Shop"), &format!("{good};Entire solution")] {
        // Arrange
        let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
        write(&mut find_window, &good);
        let before = (border_colors(&mut find_window), windows.find_window("message"), enabled(&windows));

        // Act
        write(&mut find_window, wrong);

        // Assert
        let message = windows.find_window("message");
        assert_eq!((before.1, before.2), (Value::Null, [true; 3].map(Value::from)), "{wrong:?}");
        assert!(message.as_str().is_some_and(|text| !text.trim().is_empty()), "{wrong:?}: {message}");
        assert_eq!(enabled(&windows), [false; 3], "{wrong:?}");
        assert_ne!(border_colors(&mut find_window), before.0, "{wrong:?} looks like a good text");
        let [line, around] = [MESSAGE, LOOK_IN_BOX].map(|part| bounds_of(&mut find_window, part));
        assert!(line.top() >= around.bottom() - px(1.0), "{wrong:?}: {line:?} is not under {around:?}");
        assert_eq!(windows.find_window("lookInText"), wrong);
        let outcome = windows.shell.run(FIND_ALL, &[("text", "Total")]);
        assert!(refusal(&outcome).is_some(), "{wrong:?}: {outcome:?}");
        assert_eq!(windows.shell.results()["search"], Value::Null, "{wrong:?}");
        write(&mut find_window, &good);
        assert_eq!((border_colors(&mut find_window), windows.find_window("message"), enabled(&windows)), (before.0, Value::Null, [true; 3].map(Value::from)));
    }
}

/// Covers FINDFILES-081 and FINDFILES-082: whether a folder exists is asked only when the search begins, which then names it.
#[test]
fn look_in_when_the_folder_is_missing_should_be_refused_by_the_search_only() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let missing = look_in(&files, &["Outside/Nowhere"]);

    // Act
    write(&mut find_window, &missing);
    let while_typing = (windows.find_window("message"), enabled(&windows));
    click(&mut find_window, button(FIND_ALL));
    windows.shell.settle();

    // Assert
    assert_eq!(while_typing, (Value::Null, [true; 3].map(Value::from)));
    assert!(windows.shell.status().contains("Nowhere"), "{}", windows.shell.status());
    assert_eq!(windows.shell.results()["resultCount"], 0);
}

/// Covers FINDFILES-010, FINDFILES-079 and FINDFILES-082: the arrow of the box, Alt+Down and Down open the list, and a row puts its label into the box.
#[test]
fn look_in_list_when_a_row_is_chosen_should_put_its_label_into_the_box() {
    for opener in ["arrow", "alt-down", "down"] {
        // Arrange
        let (windows, mut find_window, files) = opened().expect("the shell can be set up");
        write(&mut find_window, &look_in(&files, &["Outside"]));
        if opener == "arrow" {
            click(&mut find_window, LOOK_IN_LIST_BUTTON);
        } else {
            press(&mut find_window, opener);
        }
        let open_list = windows.find_window("openList");

        // Act
        click(&mut find_window, list_row(PLACES.len() - 1));

        // Assert
        assert_eq!((open_list, windows.find_window("openList")), (json!("lookIn"), Value::Null), "{opener}");
        assert_eq!(shown(&windows), [json!("current-document"), json!("Current document")], "{opener}");
    }
}

/// Covers FINDFILES-081 and FINDFILES-082: the folder of the dialog joins the typed ones, and takes the place of a typed place.
#[test]
fn choose_folders_when_something_was_typed_should_join_folders_and_replace_a_place() {
    let files = shop();
    let [outside, library] = ["Outside", "Shop/Library"].map(|name| look_in(&files, &[name]));
    for (typed, expected) in [(outside.clone(), format!("{outside};{library}")), ("all open documents".to_owned(), library)] {
        // Arrange
        let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
        write(&mut find_window, &typed);

        // Act
        click(&mut find_window, button(CHOOSE_FOLDERS));
        windows.shell.context.simulate_path_prompt_response(|_| Some(vec![files.path("Shop/Library")]));
        windows.shell.settle();

        // Assert
        assert_eq!(shown(&windows), [json!(expected), json!(expected)], "after {typed}");
    }
}

/// Covers FINDFILES-007, FINDFILES-038 and FINDFILES-082: what was typed is there when the window opens again, and Modify Find brings back the text of the
/// search of the results.
#[test]
fn look_in_text_when_the_window_opens_again_should_be_what_was_typed() {
    // Arrange
    let (mut windows, mut find_window, files) = opened().expect("the shell can be set up");
    let [outside, library] = ["Outside", "Shop/Library"].map(|name| look_in(&files, &[name]));
    write(&mut find_window, &outside);
    press(&mut find_window, "enter");
    windows.shell.settle();
    let mut opened_again = windows.open_find_window();
    let after_search = shown(&windows);
    write(&mut opened_again, &library);
    press(&mut opened_again, "escape");

    // Act
    windows.open_find_window();
    let after_closing = shown(&windows);
    windows.shell.run(MODIFY, &[]);

    // Assert
    assert_eq!([after_search, after_closing], [[json!(outside), json!(outside)], [json!(library), json!(library)]]);
    assert_eq!(shown(&windows), [json!(outside), json!(outside)]);
}
