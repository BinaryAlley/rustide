//! Integration tests for the window "Find and Replace" with the keyboard (FINDFILES-079), and for Modify Find after a replacement (FINDFILES-080).
//!
//! Which controls there are and which of them can be used is read from the state, so that the tests hold when a control is added or implemented.

use gpui::{Quad, VisualTestContext};
use rustide_find_in_files::FIND_WINDOW;
use rustide_theme::Theme;
use rustide_user_interface::to_color;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_NEXT, FIND_PREVIOUS, RESULTS, shop, value_at},
    replace_shell::{BEFORE, REPLACE_ALL, REPLACE_NEXT, on_disk},
    window_shell::{LOOK_IN_BOX, MODIFY, SET_CHOICE, SHOW, TEXT_BOX, WindowShell, bounds_of, button, check_box, click, list_row, press, type_text},
};

/// Opens the window on its second page (FINDFILES-001).
const SHOW_REPLACE: &str = "edit.replace-in-files";

/// The debug selector of the box with the new text.
const NEW_TEXT_BOX: &str = "find-window-new-text";

/// More presses of a key than the window has controls or a list has rows.
const MANY: usize = 40;

/// Returns the shell with the solution of [`shop`] open, its window "Find and Replace" opened by the command `show` with `text` in the box, and the files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(show: &'static str, text: &str) -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    let outcome = windows.shell.run(show, &[]);
    let mut find_window = windows.floating_window().ok_or_else(|| format!("{show} opened no window: {outcome:?}"))?;
    type_text(&mut find_window, text);
    Ok((windows, find_window, files))
}

/// Returns the identifiers of the controls that can be used, in the order in which they are shown.
fn usable(windows: &WindowShell) -> Vec<Value> {
    let controls = windows.find_window("controls").as_array().cloned().unwrap_or_default();
    let is_usable = |control: &&Value| value_at(control, "/isImplemented") == true && value_at(control, "/isEnabled") == true;
    controls.iter().filter(is_usable).map(|control| value_at(control, "/id").clone()).collect()
}

/// Presses Tab until the control `id` has the focus.
///
/// # Panics
///
/// Panics when Tab does not reach it, which makes the test fail.
pub(crate) fn tab_to(windows: &WindowShell, find_window: &mut VisualTestContext, id: &str) {
    let is_reached = (0..MANY).any(|_| {
        if windows.find_window("focusedControl") == id {
            return true;
        }
        press(find_window, "tab");
        false
    });
    assert!(is_reached, "Tab does not reach {id}, the focus is in {}", windows.find_window("focusedControl"));
}

/// Returns how many outlines in the color of the focus (THEMEDARK-245) are drawn around the middle of something in the part `part`.
fn outline_count(find_window: &mut VisualTestContext, part: &'static str) -> usize {
    let outline = to_color(Theme::dark().colors.focus_outline);
    let place = bounds_of(find_window, part);
    let (quads, scale_factor): (Vec<Quad>, f32) = find_window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    quads.iter().filter(|quad| quad.border_color == outline && place.scale(scale_factor).contains(&quad.bounds.center())).count()
}

/// Covers FINDFILES-005 and FINDFILES-079: the state names the control with the focus, also after a click, and none while the window is closed.
#[test]
fn focused_control_when_the_window_opens_should_be_the_search_text() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let before = windows.find_window("focusedControl");

    // Act
    windows.shell.run(SHOW_REPLACE, &[]);

    // Assert
    let mut find_window = windows.floating_window().expect("the window opens");
    assert_eq!((before, windows.find_window("focusedControl")), (Value::Null, json!("text")));
    for (text_box, id) in [(NEW_TEXT_BOX, "newText"), (TEXT_BOX, "text")] {
        click(&mut find_window, text_box);
        assert_eq!(windows.find_window("focusedControl"), id);
    }
    press(&mut find_window, "escape");
    assert_eq!((windows.is_open(FIND_WINDOW), windows.find_window("focusedControl")), (false, Value::Null));
}

/// Covers FINDFILES-079: Tab goes through the controls in their order and from the last to the first, and Shift+Tab goes the same way back. Both pass over
/// what cannot be used, such as the buttons while there is no text, and type nothing.
#[test]
fn tab_when_pressed_should_go_through_the_controls_that_can_be_used() {
    for (show, text) in [(SHOW, ""), (SHOW, "Total"), (SHOW_REPLACE, ""), (SHOW_REPLACE, "Total")] {
        // Arrange
        let (windows, mut find_window, _files) = opened(show, text).expect("the shell can be set up");
        let mut expected = usable(&windows);
        let start = expected.iter().position(|id| id == "text").expect("the search text can be used");
        expected.rotate_left(start);
        let has_buttons = expected.iter().any(|id| id == FIND_NEXT);

        for (key, order) in [("tab", expected.clone()), ("shift-tab", expected.iter().take(1).chain(expected.iter().skip(1).rev()).cloned().collect())] {
            // Act
            let visited: Vec<Value> = order
                .iter()
                .map(|_| {
                    let focused = windows.find_window("focusedControl");
                    press(&mut find_window, key);
                    focused
                })
                .collect();

            // Assert
            assert_eq!(visited, order, "{key} on {show} with {text:?}");
            assert_eq!(windows.find_window("focusedControl"), "text", "{key} on {show} with {text:?} does not come back");
        }
        assert_eq!((has_buttons, windows.find_window("text")), (!text.is_empty(), json!(text)), "{show}");
        assert!(expected.iter().any(|id| id == "find") && expected.iter().any(|id| id == "replace"), "{expected:?}");
    }
}

/// Covers FINDFILES-079: the focus goes on from the control that was clicked, not from the last one that Tab reached.
#[test]
fn tab_when_another_control_was_clicked_should_go_on_from_there() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
    let all = usable(&windows);
    let next = all.iter().skip_while(|id| *id != "newText").nth(1).expect("a control follows the new text").clone();

    // Act
    click(&mut find_window, NEW_TEXT_BOX);
    press(&mut find_window, "tab");

    // Assert
    assert_eq!(windows.find_window("focusedControl"), next);
}

/// Covers FINDFILES-079: Space switches each check box on and off, and nothing else changes.
#[test]
fn space_when_a_check_box_has_the_focus_should_switch_it() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
    let ids: Vec<Value> = usable(&windows).into_iter().filter(|id| windows.control(id.as_str().unwrap_or_default())["kind"] == "checkBox").collect();
    assert!(ids.len() >= 4, "{ids:?}");

    for id in ids.iter().filter_map(Value::as_str) {
        tab_to(&windows, &mut find_window, id);
        let before = windows.find_window("controls");

        // Act
        press(&mut find_window, "space");
        let switched = windows.control(id)["isChecked"].clone();
        let focused = windows.find_window("focusedControl");
        press(&mut find_window, "space");

        // Assert
        assert_eq!(switched.as_bool(), windows.control(id)["isChecked"].as_bool().map(|is_checked| !is_checked), "{id}");
        assert_eq!((focused, windows.find_window("controls")), (json!(id), before), "{id}");
        assert_eq!(windows.find_window("text"), "Total", "{id}");
    }
    assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null);
}

/// Covers FINDFILES-002 and FINDFILES-079: Space and Enter choose the page whose name has the focus. Enter does not search there.
#[test]
fn page_when_space_or_enter_is_pressed_should_be_chosen() {
    for key in ["space", "enter"] {
        // Arrange
        let (windows, mut find_window, _files) = opened(SHOW, "Total").expect("the shell can be set up");
        let mut pages = Vec::new();

        // Act
        for page in ["replace", "find"] {
            tab_to(&windows, &mut find_window, page);
            press(&mut find_window, key);
            windows.shell.settle();
            pages.push(windows.find_window("page"));
        }

        // Assert
        assert_eq!(pages, ["replace", "find"], "{key}");
        assert_eq!((windows.shell.state(RESULTS)["search"].clone(), windows.shell.selected_text()), (Value::Null, String::new()), "{key}");
        assert!(windows.is_open(FIND_WINDOW), "{key}");
    }
}

/// Covers FINDFILES-079: Space and Enter press the button that has the focus, and not the default one.
#[test]
fn button_when_space_or_enter_is_pressed_should_be_pressed() {
    for key in ["space", "enter"] {
        for command in [FIND_NEXT, FIND_PREVIOUS] {
            // Arrange
            let (windows, mut find_window, _files) = opened(SHOW, "Total").expect("the shell can be set up");
            tab_to(&windows, &mut find_window, command);

            // Act
            press(&mut find_window, key);
            windows.shell.settle();

            // Assert
            assert_eq!(windows.shell.selected_text(), "Total", "{key} on {command}");
            assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null, "{key} on {command} searched for all");
        }
        let (windows, mut find_window, files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
        tab_to(&windows, &mut find_window, "newText");
        type_text(&mut find_window, "Sum");
        tab_to(&windows, &mut find_window, REPLACE_ALL);
        press(&mut find_window, key);
        windows.shell.settle();
        assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), "one Sum here\n", "{key}");
    }
}

/// Covers FINDFILES-006 and FINDFILES-079: in every control that is no button and no page, Enter presses the default button: Find All on the first page, and
/// Find Next on the second one, which replaces nothing. The control itself does not change.
#[test]
fn enter_when_another_control_has_the_focus_should_press_the_default_button() {
    let (first, ..) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
    let others = |windows: &WindowShell| -> Vec<String> {
        let all = usable(windows).into_iter().filter_map(|id| id.as_str().map(str::to_owned));
        all.filter(|id| !["page", "button"].map(Value::from).contains(&windows.control(id)["kind"])).collect()
    };
    let ids = others(&first);
    assert!(ids.len() >= 7, "{ids:?}");

    for (show, id) in [SHOW, SHOW_REPLACE].into_iter().flat_map(|show| ids.iter().map(move |id| (show, id.as_str()))) {
        // Arrange
        let (windows, mut find_window, files) = opened(show, "Total").expect("the shell can be set up");
        if windows.control(id).is_null() {
            continue;
        }
        tab_to(&windows, &mut find_window, id);
        let before = windows.control(id);

        // Act
        press(&mut find_window, "enter");
        windows.shell.settle();

        // Assert
        let has_found_all = windows.shell.state(RESULTS)["search"]["text"] == "Total";
        assert_eq!((has_found_all, windows.shell.selected_text() == "Total"), (show == SHOW, show == SHOW_REPLACE), "{id} on {show}");
        assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), BEFORE, "{id}");
        windows.shell.run(show, &[]);
        assert_eq!(windows.control(id), before, "{id} on {show}");
    }
}

/// Covers FINDFILES-079: a space belongs to the text in a box that has the focus.
#[test]
fn space_when_a_text_box_has_the_focus_should_be_typed() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "one").expect("the shell can be set up");

    // Act
    type_text(&mut find_window, " Total");
    tab_to(&windows, &mut find_window, "newText");
    type_text(&mut find_window, "a b");

    // Assert
    assert_eq!((windows.find_window("text"), windows.find_window("newText")), (json!("one Total"), json!("a b")));
}

/// Covers FINDFILES-006 and FINDFILES-079: arrow down opens the list of each box that has one, the state names it, and Esc closes only the list. The focus
/// stays in the box.
#[test]
fn list_when_down_is_pressed_should_open_and_escape_should_close_only_the_list() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
    windows.shell.replace("nowhere", "new", &[]);
    let boxes: Vec<&str> = ["text", "newText", "lookIn", "fileTypes"].into_iter().filter(|id| windows.control(id)["isImplemented"] == true).collect();
    assert!(boxes.len() >= 3, "{boxes:?}");

    for id in boxes {
        tab_to(&windows, &mut find_window, id);
        let before = windows.control(id);

        // Act
        press(&mut find_window, "down");
        let while_open = (windows.find_window("openList"), find_window.debug_bounds(list_row(0)).is_some());
        press(&mut find_window, "escape");

        // Assert
        assert_eq!(while_open, (json!(id), true), "{id}");
        assert_eq!((windows.find_window("openList"), windows.find_window("focusedControl")), (Value::Null, json!(id)), "{id}");
        assert_eq!((windows.is_open(FIND_WINDOW), windows.control(id)), (true, before), "{id}");
    }
}

/// Covers FINDFILES-079: in an open list the arrows go from row to row and Enter takes the row, for the texts and for Look in. Enter does not press the
/// default button then.
#[test]
fn list_when_enter_is_pressed_should_take_the_row_and_start_nothing() {
    for (id, field) in [("text", "text"), ("newText", "newText"), ("lookIn", "lookIn")] {
        // Arrange
        let mut taken = Vec::new();
        for count in 1..=4 {
            let (windows, mut find_window, files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
            windows.shell.open(&files.path("Shop/App/Cart.cs"));
            for index in 0..5 {
                windows.shell.replace(&format!("nowhere {index}"), &format!("new {index}"), &[]);
            }
            for (choice, value) in [("text", "Total"), ("newText", "Sum"), ("lookIn", "entire-solution")] {
                windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
            }
            tab_to(&windows, &mut find_window, id);
            press(&mut find_window, "down");

            // Act
            for _ in 0..count {
                press(&mut find_window, "down");
            }
            press(&mut find_window, "enter");
            windows.shell.settle();

            // Assert
            assert_eq!((windows.find_window("openList"), windows.find_window("focusedControl")), (Value::Null, json!(id)), "{count}");
            assert_eq!(windows.shell.state(RESULTS)["search"]["text"], "nowhere 4", "{id}, {count}: a search was started");
            assert_eq!(windows.shell.selected_text(), "", "{id}, {count}: a match was searched for");
            taken.push(windows.find_window(field).to_string());
        }
        taken.dedup();
        assert!(taken.len() >= 3, "{id}: the arrows reach only {taken:?}");
    }
}

/// Covers FINDFILES-079 and THEMEDARK-245: the control with the focus has the outline of the theme, and loses it with the focus.
#[test]
fn control_when_it_has_the_focus_should_have_the_outline() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "Total").expect("the shell can be set up");
    let parts = [
        ("text", TEXT_BOX),
        ("newText", NEW_TEXT_BOX),
        ("matchCase", check_box("matchCase")),
        ("preserveCase", check_box("preserveCase")),
        ("lookIn", LOOK_IN_BOX),
        (FIND_NEXT, button(FIND_NEXT)),
        (REPLACE_NEXT, button(REPLACE_NEXT)),
        ("replace", "find-window-page-replace"),
    ];
    // The search text has the focus already, so its count without it is not known.
    let without_focus = parts.map(|(id, part)| if id == "text" { 0 } else { outline_count(&mut find_window, part) });

    for ((id, part), count_before) in parts.into_iter().zip(without_focus) {
        // Act
        tab_to(&windows, &mut find_window, id);

        // Assert
        let with_focus = outline_count(&mut find_window, part);
        assert!(with_focus > count_before, "{id}: {with_focus} outlines with the focus, {count_before} without");
    }
}

/// Covers FINDFILES-079: Tab cannot be typed into the box, so a tab character is looked for with `\t` in a regular expression.
#[test]
fn find_all_when_the_expression_has_a_tab_should_find_it() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "one\tTotal\none Total\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut find_window = windows.open_find_window();

    // Act
    type_text(&mut find_window, r"one\tTotal");
    tab_to(&windows, &mut find_window, "useRegularExpressions");
    press(&mut find_window, "space enter");
    windows.shell.settle();

    // Assert
    let results = windows.shell.results();
    assert_eq!((&results["search"]["text"], &results["counts"]["matchingLines"]), (&json!(r"one\tTotal"), &json!(1)), "{results}");
}

/// Covers FINDFILES-080: after a replacement Modify Find opens the page for replacing with its texts and its choices, whatever the window has now. An empty
/// new text is one too.
#[test]
fn modify_find_when_the_results_are_of_a_replacement_should_open_the_page_for_replacing() {
    for new_text in ["Sum", ""] {
        // Arrange
        let (windows, _find_window, files) = opened(SHOW, "").expect("the shell can be set up");
        windows.shell.open(&files.path("Shop/App/Cart.cs"));
        windows.shell.replace("total", new_text, &[("matchWholeWord", "true"), ("preserveCase", "true"), ("lookIn", "current-document")]);
        for (choice, value) in [
            ("text", "other"),
            ("newText", "another"),
            ("matchWholeWord", "false"),
            ("preserveCase", "false"),
            ("matchCase", "true"),
            ("lookIn", "entire-solution"),
        ] {
            windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
        }

        // Act
        windows.shell.run(MODIFY, &[]);

        // Assert
        let shown = ["page", "text", "newText", "lookIn"].map(|field| windows.find_window(field));
        assert_eq!(shown, [json!("replace"), json!("total"), json!(new_text), json!("current-document")], "{new_text:?}");
        let checked = ["matchCase", "matchWholeWord", "preserveCase"].map(|id| windows.control(id)["isChecked"].clone());
        assert_eq!(checked, [false, true, true].map(Value::from), "{new_text:?}");
    }
}

/// Covers FINDFILES-038 and FINDFILES-080: after a search it opens the page for finding, also when the window was used for replacing before.
#[test]
fn modify_find_when_the_results_are_of_a_search_should_open_the_page_for_finding() {
    // Arrange
    let (windows, _find_window, _files) = opened(SHOW_REPLACE, "").expect("the shell can be set up");
    windows.shell.replace("nowhere", "Sum", &[]);
    windows.shell.find("Total", &[]);

    // Act
    windows.shell.run(MODIFY, &[]);

    // Assert
    assert_eq!((windows.find_window("page"), windows.find_window("text")), (json!("find"), json!("Total")));
}

/// Covers FINDFILES-079: a click on a check box or a button that can be used gives it the focus, one that is disabled leaves the focus where it is, and
/// Enter in a box with a text does not send it back to where it was before.
#[test]
fn control_when_clicked_should_have_the_focus_only_if_it_can_be_used() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW_REPLACE, "nowhere").expect("the shell can be set up");
    let steps = [
        (check_box("matchCase"), "matchCase"),
        (check_box("appendResults"), "matchCase"),
        (button(FIND_NEXT), FIND_NEXT),
        (button("find-in-files.choose-folders"), "find-in-files.choose-folders"),
        (NEW_TEXT_BOX, "newText"),
        ("find-window-text-list-button", "text"),
    ];

    for (part, expected) in steps {
        // Act
        click(&mut find_window, part);
        windows.shell.settle();

        // Assert
        assert_eq!(windows.find_window("focusedControl"), expected, "{part}");
    }
    press(&mut find_window, "escape");
    click(&mut find_window, NEW_TEXT_BOX);
    press(&mut find_window, "enter");
    assert_eq!(windows.find_window("focusedControl"), "newText");
}

/// Covers FINDFILES-006 and FINDFILES-079: Esc closes the window from every control.
#[test]
fn escape_when_a_check_box_has_the_focus_should_close_the_window() {
    // Arrange
    let (windows, mut find_window, _files) = opened(SHOW, "Total").expect("the shell can be set up");
    tab_to(&windows, &mut find_window, "matchCase");

    // Act
    press(&mut find_window, "escape");

    // Assert
    assert!(!windows.is_open(FIND_WINDOW));
}
