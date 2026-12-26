//! Integration tests for the window "Find and Replace" (FINDFILES-001 to FINDFILES-007, FINDFILES-010, FINDFILES-017).

use gpui::{Background, Hsla, Pixels, Quad, VisualTestContext, px};
use rustide_commands::CommandOutcome;
use rustide_find_in_files::{FIND_RESULTS_WINDOW, FIND_WINDOW};
use rustide_theme::Theme;
use rustide_user_interface::{CLOSE_TOOL_WINDOW, DOCK, RESET_WINDOW_LAYOUT, to_color};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FIND_PREVIOUS, RESULTS, SEARCH, SKIP_FILE, file_name, shop, value_at},
    stand_ins::EXPLORER,
    window_shell::{LOOK_IN_BOX, SET_CHOICE, SHOW, TEXT_BOX, TEXT_LIST_BUTTON, WindowShell, bounds_of, button, check_box, click, list_row, press, type_text},
};

/// The check boxes of the first stage by their ids, which are the arguments of the commands that search.
const OPTIONS: [&str; 3] = ["matchCase", "matchWholeWord", "useRegularExpressions"];

/// The buttons of the first page.
const BUTTONS: [&str; 4] = [FIND_PREVIOUS, FIND_NEXT, SKIP_FILE, FIND_ALL];

/// Returns the shell with the solution of [`shop`] open, its window "Find and Replace", and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    let find_window = windows.open_find_window();
    Ok((windows, find_window, files))
}

/// Returns whether `actual` is `expected` pixels, but for rounding.
fn is_about(actual: Pixels, expected: f32) -> bool {
    (actual - px(expected)).abs() < px(0.6)
}

/// Returns whether each check box is on, in the order of [`OPTIONS`].
fn checked(windows: &WindowShell) -> [Value; 3] {
    OPTIONS.map(|option| value_at(&windows.control(option), "/isChecked").clone())
}

/// Returns whether each button is enabled, in the order of [`BUTTONS`].
fn enabled(windows: &WindowShell) -> [Value; 4] {
    BUTTONS.map(|command| value_at(&windows.control(command), "/isEnabled").clone())
}

/// Returns the fill and the border of what is painted over the whole width of the box with the search text, while the box has the focus.
fn look_of_text_box(window: &mut VisualTestContext) -> Vec<(Background, Hsla)> {
    click(window, TEXT_BOX);
    look_of(window, TEXT_BOX)
}

/// Returns the fill and the border of what is painted over the whole width of the element with the debug selector `selector`.
fn look_of(window: &mut VisualTestContext, selector: &'static str) -> Vec<(Background, Hsla)> {
    let bounds = bounds_of(window, selector);
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let bounds = bounds.scale(scale_factor);
    let is_in_box = |quad: &&Quad| bounds.contains(&quad.bounds.center()) && quad.bounds.size.width >= bounds.size.width * 0.9;
    quads.iter().filter(is_in_box).filter(|quad| quad.bounds.size.width <= bounds.size.width * 1.1).map(|quad| (quad.background, quad.border_color)).collect()
}

/// Covers FINDFILES-001: the window floats with the size of the spec, and running the command again does not open a second one.
#[test]
fn find_in_files_when_run_twice_should_open_one_floating_window() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    // Act
    let outcomes = [windows.shell.run(SHOW, &[]), windows.shell.run(SHOW, &[])];

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    let bounds = windows.floating_bounds();
    assert_eq!((value_at(&bounds, "/width").as_f64(), value_at(&bounds, "/height").as_f64()), (Some(538.0), Some(569.0)), "{bounds}");
    assert_eq!(windows.shell.context.windows().len(), 2);
    assert!(windows.floating_window().is_some());
    assert_eq!(windows.title_of(FIND_WINDOW), "Find and Replace");
}

/// Covers FINDFILES-001 and MENUBAR-031: the shortcut works from a document, and the window can be docked like any other.
#[test]
fn find_in_files_when_its_shortcut_is_pressed_in_a_document_should_open_the_window() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let was_open = windows.is_open(FIND_WINDOW);

    // Act
    press(&mut windows.main, "ctrl-shift-f");

    // Assert
    assert_eq!((was_open, windows.is_open(FIND_WINDOW)), (false, true));
    windows.shell.run(DOCK.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);
    assert_eq!((windows.is_open(FIND_WINDOW), windows.floating_bounds()), (true, Value::Null));
}

/// Covers FINDFILES-001 and DOCK-023: docked for the first time, the window is the last tab beside Solution Explorer. Reset Window Layout closes it, and it
/// floats when it is opened the next time.
#[test]
fn dock_when_the_window_was_never_docked_should_put_it_beside_solution_explorer_until_the_layout_is_reset() {
    // Arrange
    let (mut windows, _find_window, _files) = opened().expect("the shell can be set up");

    // Act
    windows.shell.run(DOCK.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);
    let docked = (windows.tabs_beside(EXPLORER), windows.floating_window().is_some());
    windows.main.run_until_parked();
    let is_drawn = windows.main.debug_bounds(TEXT_BOX).is_some();
    windows.shell.run(RESET_WINDOW_LAYOUT.as_str(), &[]);
    let after_reset = (windows.is_open(FIND_WINDOW), windows.tabs_beside(EXPLORER));
    windows.open_find_window();

    // Assert
    assert_eq!(docked, (vec![EXPLORER.to_string(), FIND_WINDOW.to_string()], false));
    assert!(is_drawn, "the docked window is not shown");
    assert_eq!(after_reset, (false, vec![EXPLORER.to_string()]));
    assert_eq!(value_at(&windows.floating_bounds(), "/width").as_f64(), Some(538.0));
}

/// Covers FINDFILES-002, FINDFILES-003, FINDFILES-004 and NOTDONE-006: every control of the first page in its order, with what works in this stage.
#[test]
fn window_when_opened_should_list_the_controls_of_the_spec() {
    // Arrange
    let (windows, _find_window, _files) = opened().expect("the shell can be set up");

    // Act
    let controls = windows.find_window("controls").as_array().cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = controls.iter().map(|control| json!([control["kind"], control["id"], control["text"], control["isImplemented"]])).collect();
    let expected = [
        json!(["page", "find", "Find in Files", true]),
        json!(["page", "replace", "Replace in Files", true]),
        json!(["textBox", "text", "Find", true]),
        json!(["checkBox", "matchCase", "Match case", true]),
        json!(["checkBox", "matchWholeWord", "Match whole word", true]),
        json!(["checkBox", "useRegularExpressions", "Use regular expressions", true]),
        json!(["dropDownBox", "lookIn", "Look in", true]),
        json!(["button", "find-in-files.choose-folders", "...", true]),
        json!(["checkBox", "includeExternalItems", "Include external items", false]),
        json!(["checkBox", "includeMiscellaneousFiles", "Include miscellaneous files", true]),
        json!(["dropDownBox", "fileTypes", "File types", true]),
        json!(["checkBox", "appendResults", "Append Results", true]),
        json!(["dropDownBox", "appendWindow", "", true]),
        json!(["button", FIND_PREVIOUS, "Find Previous", true]),
        json!(["button", FIND_NEXT, "Find Next", true]),
        json!(["button", SKIP_FILE, "Skip File", true]),
        json!(["button", FIND_ALL, "Find All", true]),
    ];
    assert_eq!(listed, expected);
    assert_eq!(windows.find_window("page"), "find");
    assert_eq!(checked(&windows), [false, false, false]);
    assert_eq!(windows.find_window("lookIn"), "entire-solution");
}

/// Covers FINDFILES-003, FINDFILES-004 and the measurements of the spec.
#[test]
fn window_when_drawn_should_place_the_controls_as_measured() {
    // Arrange
    let (_windows, mut find_window, _files) = opened().expect("the shell can be set up");

    // Act
    let text = bounds_of(&mut find_window, TEXT_BOX);
    let [case, word, expression] = OPTIONS.map(|option| bounds_of(&mut find_window, check_box(option)));
    let look_in = bounds_of(&mut find_window, LOOK_IN_BOX);
    let [previous, next, skip, all] = BUTTONS.map(|command| bounds_of(&mut find_window, button(command)));

    // Assert
    assert!(is_about(text.size.height, 25.0), "{text:?}");
    assert!(is_about(word.top() - case.top(), 24.0) && is_about(expression.top() - word.top(), 24.0), "{case:?}, {word:?}, {expression:?}");
    assert!(is_about(word.left() - case.left(), 0.0) && is_about(expression.left() - case.left(), 0.0), "{case:?}, {word:?}, {expression:?}");
    assert!(text.bottom() <= case.top(), "{text:?}, {case:?}");
    assert!(expression.bottom() <= look_in.top(), "{expression:?}, {look_in:?}");
    assert!(look_in.bottom() <= previous.top(), "{look_in:?}, {previous:?}");
    for bounds in [previous, next, skip, all] {
        assert!(is_about(bounds.size.width, 106.0) && is_about(bounds.size.height, 23.0), "{bounds:?}");
    }
    assert!(is_about(next.left() - previous.right(), 8.0) && is_about(skip.left() - next.right(), 8.0), "{previous:?}, {next:?}, {skip:?}");
    assert!(is_about(next.top() - previous.top(), 0.0) && is_about(skip.top() - previous.top(), 0.0), "{previous:?}, {next:?}, {skip:?}");
    assert!(is_about(all.top() - previous.top(), 39.0), "{previous:?}, {all:?}");
}

/// Covers FINDFILES-004: without a text nothing can be started, neither by a click nor by Enter.
#[test]
fn buttons_when_the_text_is_empty_should_be_disabled() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    let before = enabled(&windows);

    // Act
    for command in BUTTONS {
        click(&mut find_window, button(command));
    }
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "enter");

    // Assert
    assert_eq!(before, [false; 4]);
    assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null);
    assert_eq!(windows.shell.state(SEARCH)["step"], Value::Null);
    type_text(&mut find_window, "T");
    assert_eq!(enabled(&windows), [true; 4]);
    press(&mut find_window, "backspace");
    assert_eq!(enabled(&windows), [false; 4]);
}

/// Covers FINDFILES-004 and the table of colors: the default button of each page has the accent color, the others that of a button, and none has a border.
#[test]
fn buttons_when_enabled_should_have_the_accent_color_only_on_the_default_button() {
    let colors = Theme::dark().colors;
    for (page, default) in [("find", FIND_ALL), ("replace", FIND_NEXT)] {
        // Arrange
        let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
        type_text(&mut find_window, "T");
        windows.shell.run(SET_CHOICE, &[("choice", "page"), ("value", page)]);
        find_window.run_until_parked();

        for command in [FIND_PREVIOUS, FIND_NEXT, SKIP_FILE].into_iter().chain((default == FIND_ALL).then_some(FIND_ALL)) {
            // Act
            let look = look_of(&mut find_window, button(command));

            // Assert
            let expected = if command == default { colors.dialog_accent_button_fill } else { colors.dialog_button_fill };
            let drawn: Vec<_> = look.iter().map(|(fill, border)| (fill.as_solid(), border.a)).collect();
            assert_eq!(drawn, [(Some(to_color(expected)), 0.0)], "{command} on the page {page}");
        }
    }
}

/// Covers FINDFILES-003, THEMEDARK-206 and NOTDONE-004: the check boxes follow the theme, so none has a light fill, and those that do nothing yet are red.
#[test]
fn check_box_when_drawn_should_have_an_outline_in_the_color_of_its_state_and_no_light_fill() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    // Append Results can be used once there are results.
    windows.shell.find("Total", &[]);
    find_window.run_until_parked();
    let colors = Theme::dark().colors;
    let choices = OPTIONS.into_iter().chain(["includeMiscellaneousFiles", "appendResults"]).map(|option| (option, colors.dialog_check_box_outline));
    let planned = ["includeExternalItems"].map(|choice| (choice, colors.not_implemented_text));

    for (choice, expected) in choices.chain(planned) {
        // Act
        let row = bounds_of(&mut find_window, check_box(choice));
        let (quads, scale_factor) = find_window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));

        // Assert
        let in_the_row: Vec<Quad> = quads.into_iter().filter(|quad| row.scale(scale_factor).contains(&quad.bounds.center())).collect();
        assert!(in_the_row.iter().any(|quad| quad.border_color == to_color(expected)), "{choice}: {in_the_row:?}");
        assert!(in_the_row.iter().all(|quad| quad.background.as_solid() != Some(to_color(colors.check_box_fill))), "{choice}: {in_the_row:?}");
    }
}

/// Covers FINDFILES-003 and FINDFILES-004: what the window shows is what is searched for.
#[test]
fn find_all_when_clicked_should_search_with_what_the_window_shows() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    type_text(&mut find_window, "Tot.l");
    for option in OPTIONS {
        click(&mut find_window, check_box(option));
    }
    let shown = checked(&windows);

    // Act
    click(&mut find_window, button(FIND_ALL));
    windows.shell.settle();

    // Assert
    let results = windows.shell.results();
    assert_eq!(shown, [true; 3]);
    let used = ["text", "matchCase", "matchWholeWord", "useRegularExpressions", "lookIn"].map(|name| results["search"][name].clone());
    assert_eq!(used, [json!("Tot.l"), json!(true), json!(true), json!(true), json!("entire-solution")]);
    assert_eq!(results["counts"]["matchingLines"], 6, "{results}");
}

/// Covers FINDFILES-003: a click on a check box that is on turns it off again.
#[test]
fn check_box_when_clicked_twice_should_be_as_before() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");

    for (index, option) in OPTIONS.into_iter().enumerate() {
        // Act
        click(&mut find_window, check_box(option));
        let once = checked(&windows);
        click(&mut find_window, check_box(option));

        // Assert
        let expected: Vec<bool> = (0..OPTIONS.len()).map(|other| other == index).collect();
        assert_eq!(once.to_vec(), expected, "{option}");
        assert_eq!(checked(&windows), [false; 3], "{option}");
    }
}

/// Covers FINDFILES-004 and FINDFILES-023: the other buttons go from match to match, and the window stays for the next click.
#[test]
fn find_next_when_clicked_should_go_to_the_matches_and_keep_the_window() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    type_text(&mut find_window, "Total");
    let mut reached = Vec::new();

    for command in [FIND_NEXT, FIND_NEXT, FIND_PREVIOUS, SKIP_FILE] {
        // Act
        click(&mut find_window, button(command));
        windows.shell.settle();

        // Assert
        assert_eq!(windows.shell.selected_text(), "Total", "{command}");
        assert!(windows.is_open(FIND_WINDOW), "{command}");
        reached.push(file_name(&windows.shell.active_document()));
    }
    assert_ne!(reached[0], reached[1], "every file has one match: {reached:?}");
    assert_eq!(reached[0], reached[2], "Find Previous goes back: {reached:?}");
    assert_eq!(reached[1], reached[3], "Skip File goes on in the next file: {reached:?}");
    assert!(!windows.is_open(FIND_RESULTS_WINDOW), "only Find All lists results");
}

/// Covers FINDFILES-017: an expression that is not valid is explained under the box, and nothing can be started until it is.
#[test]
fn text_when_it_is_no_valid_expression_should_say_why_and_disable_the_buttons() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    type_text(&mut find_window, "(Total");
    let as_plain_text = (windows.find_window("message"), enabled(&windows));

    // Act
    click(&mut find_window, check_box("useRegularExpressions"));

    // Assert
    let message = windows.find_window("message");
    assert_eq!(as_plain_text, (Value::Null, [true; 4].map(Value::from)));
    assert!(message.as_str().is_some_and(|text| !text.trim().is_empty()), "{message}");
    assert_eq!(enabled(&windows), [false; 4]);
    let [message_line, text] = ["find-window-message", TEXT_BOX].map(|part| bounds_of(&mut find_window, part));
    assert!(message_line.top() >= text.bottom(), "the line is not under the box");
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "end");
    type_text(&mut find_window, ")");
    assert_eq!((windows.find_window("message"), enabled(&windows)), (Value::Null, [true; 4].map(Value::from)));
}

/// Covers FINDFILES-017: while the expression is not valid, the box looks different.
#[test]
fn text_box_when_the_expression_is_not_valid_should_have_the_look_of_a_wrong_field() {
    // Arrange
    let (_windows, mut find_window, _files) = opened().expect("the shell can be set up");
    type_text(&mut find_window, "(Total");
    let as_plain_text = look_of_text_box(&mut find_window);

    // Act
    click(&mut find_window, check_box("useRegularExpressions"));
    let as_wrong_expression = look_of_text_box(&mut find_window);
    press(&mut find_window, "end");
    type_text(&mut find_window, ")");
    let as_expression = look_of_text_box(&mut find_window);

    // Assert
    assert!(!as_plain_text.is_empty(), "the box is not painted");
    assert_ne!(as_wrong_expression, as_plain_text);
    assert_eq!(as_expression, as_plain_text);
}

/// Covers FINDFILES-005: the text is the selected one, or the word at the caret, or else the last text. It is selected, so that typing replaces it.
#[test]
fn find_in_files_when_run_should_begin_with_the_text_at_hand() {
    // The numbers are the bytes of "one Total here" between which the selection is.
    let cases = [("the selected text", Some((4, 7)), "Tot"), ("the word at the caret", Some((6, 6)), "Total"), ("the last text", None, "here")];

    for (case, selected, expected) in cases {
        // Arrange
        let files = shop();
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("here", &[]);
        if let Some((anchor, head)) = selected {
            let path = files.path("Shop/App/Cart.cs");
            windows.shell.open(&path);
            let arguments = [("path", path.to_string_lossy().into_owned()), ("anchor", anchor.to_string()), ("head", head.to_string())];
            windows.shell.run("editor.set-selection", &arguments.each_ref().map(|(name, value)| (*name, value.as_str())));
        }

        // Act
        let mut find_window = windows.open_find_window();

        // Assert
        assert_eq!((windows.find_window("text"), windows.find_window("selectedText")), (json!(expected), json!(expected)), "{case}");
        type_text(&mut find_window, "new");
        assert_eq!(windows.find_window("text"), "new", "{case}: typing does not replace the text");
    }
}

/// Covers FINDFILES-006: Enter does what Find All does, and Find All closes the window only while it floats.
#[test]
fn enter_when_pressed_in_the_box_should_find_all_and_close_only_the_floating_window() {
    for is_docked in [false, true] {
        // Arrange
        let files = shop();
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        let mut window = windows.open_find_window();
        if is_docked {
            windows.shell.run(DOCK.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);
            window = windows.main.clone();
            window.run_until_parked();
            click(&mut window, TEXT_BOX);
        }
        type_text(&mut window, "Total");

        // Act
        press(&mut window, "enter");
        windows.shell.settle();

        // Assert
        let results = windows.shell.results();
        assert_eq!((&results["search"]["text"], &results["search"]["status"]), (&json!("Total"), &json!("finished")), "docked: {is_docked}");
        assert_eq!(windows.is_open(FIND_WINDOW), is_docked, "docked: {is_docked}");
        assert!(windows.is_open(FIND_RESULTS_WINDOW), "docked: {is_docked}");
    }
}

/// Covers FINDFILES-006: Esc closes an open list first and the window the next time.
#[test]
fn escape_when_a_list_is_open_should_close_the_list_before_the_window() {
    for (opener, list) in [(TEXT_LIST_BUTTON, "text"), (LOOK_IN_BOX, "lookIn")] {
        // Arrange
        let files = shop();
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("Total", &[]);
        let mut find_window = windows.open_find_window();
        click(&mut find_window, opener);
        let open_list = windows.find_window("openList");

        // Act
        press(&mut find_window, "escape");
        let after_once = (windows.find_window("openList"), windows.is_open(FIND_WINDOW));
        press(&mut find_window, "escape");

        // Assert
        assert_eq!(open_list, list);
        assert_eq!(after_once, (Value::Null, true), "{list}");
        assert!(!windows.is_open(FIND_WINDOW), "{list}");
    }
}

/// Covers FINDFILES-003: the box has a list of earlier texts, the last one first, and a click puts one into the box.
#[test]
fn earlier_texts_when_one_is_chosen_should_put_it_into_the_box() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    for text in ["one", "Total", "here"] {
        windows.shell.find(text, &[]);
    }
    let mut find_window = windows.open_find_window();
    let results = windows.shell.results();
    click(&mut find_window, TEXT_LIST_BUTTON);

    // Act
    click(&mut find_window, list_row(1));

    // Assert
    assert_eq!((windows.find_window("text"), windows.find_window("openList")), (json!("Total"), Value::Null));
    assert_eq!(windows.shell.results(), results, "choosing a text searches already");
}

/// Covers FINDFILES-003 and QUICKFIND-056: the arrow keys and Enter choose from the lists of the window, and Enter there searches nothing.
#[test]
fn lists_when_used_with_the_keyboard_should_choose_the_row_that_the_keys_went_to() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    for text in ["one", "Total", "here"] {
        windows.shell.find(text, &[]);
    }
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut find_window = windows.open_find_window();
    let (results, place) = (windows.shell.results(), windows.find_window("lookIn"));

    // Act
    click(&mut find_window, TEXT_LIST_BUTTON);
    for keys in ["down", "down", "enter"] {
        press(&mut find_window, keys);
    }
    click(&mut find_window, LOOK_IN_BOX);
    for keys in ["down", "enter"] {
        press(&mut find_window, keys);
    }

    // Assert
    assert_eq!((windows.find_window("text"), windows.find_window("openList")), (json!("Total"), Value::Null));
    assert_ne!(windows.find_window("lookIn"), place, "the list of places begins at the present one");
    assert_eq!(windows.shell.results(), results, "choosing searches already");
}

/// Covers FINDFILES-003 and FINDFILES-010: the list offers the places there are, and the search goes to the chosen one.
#[test]
fn look_in_when_a_place_is_chosen_should_search_there() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut find_window = windows.open_find_window();
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "Total");
    let choices = windows.shell.state(SEARCH)["lookInChoices"].as_array().cloned().unwrap_or_default();
    let mut available = choices.iter().filter(|choice| choice["isAvailable"] == true);
    let position = available.position(|choice| choice["id"] == "current-document").expect("a document is open");
    click(&mut find_window, LOOK_IN_BOX);

    // Act
    click(&mut find_window, list_row(position));

    // Assert
    assert_eq!((windows.find_window("lookIn"), windows.find_window("openList")), (json!("current-document"), Value::Null));
    click(&mut find_window, button(FIND_ALL));
    windows.shell.settle();
    assert_eq!(windows.shell.results()["counts"]["searchedFiles"], 1);
}

/// Covers FINDFILES-007: the choices are there again when the window is opened the next time.
#[test]
fn find_in_files_when_the_window_was_closed_should_show_the_choices_again() {
    // Arrange
    let (mut windows, mut find_window, _files) = opened().expect("the shell can be set up");
    type_text(&mut find_window, "Total");
    click(&mut find_window, check_box("matchWholeWord"));
    click(&mut find_window, button(FIND_ALL));
    windows.shell.settle();
    windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);

    // Act
    windows.open_find_window();

    // Assert
    assert_eq!(windows.find_window("text"), "Total");
    assert_eq!(checked(&windows), [false, true, false]);
}

/// Covers the edge case without a solution: the list offers only the places there are, so not the solution and its projects.
#[test]
fn look_in_when_no_solution_is_open_should_offer_only_the_places_there_are() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(None).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut find_window = windows.open_find_window();
    let choices = windows.shell.state(SEARCH)["lookInChoices"].as_array().cloned().unwrap_or_default();
    let available: Vec<&Value> = choices.iter().filter(|choice| choice["isAvailable"] == true).map(|choice| &choice["id"]).collect();

    // Act
    click(&mut find_window, LOOK_IN_BOX);

    // Assert
    let drawn = (0..choices.len()).filter(|index| find_window.debug_bounds(list_row(*index)).is_some()).count();
    assert!(!available.is_empty() && available.iter().all(|id| *id != "entire-solution" && *id != "current-project"), "{available:?}");
    assert_eq!(drawn, available.len(), "{available:?}");
}

/// Covers FINDFILES-007 and ADR 0004: the window has the choices and the earlier texts also when Rustide is started again, those included that no search has
/// used yet.
#[test]
fn find_in_files_when_rustide_is_started_again_should_show_the_choices_again() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.find("Price", &[]);
    windows.shell.find("Total", &[("matchWholeWord", "true")]);
    windows.shell.run(SET_CHOICE, &[("choice", "matchCase"), ("value", "true")]);
    windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", "current-directory")]);
    drop(windows);

    // Act
    let mut restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    let mut find_window = restarted.open_find_window();

    // Assert
    assert_eq!((restarted.find_window("text"), restarted.find_window("lookIn")), (json!("Total"), json!("current-directory")));
    assert_eq!(checked(&restarted), [true, true, false]);
    click(&mut find_window, TEXT_LIST_BUTTON);
    click(&mut find_window, list_row(1));
    assert_eq!(restarted.find_window("text"), "Price");
}
