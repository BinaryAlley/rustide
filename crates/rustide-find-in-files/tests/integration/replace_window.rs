//! Integration tests for the page "Replace in Files" of the window "Find and Replace" (FINDFILES-001 to FINDFILES-004, FINDFILES-006, FINDFILES-007 and
//! FINDFILES-057), and for what the results' window says of a replacement (FINDFILES-030, FINDFILES-031 and FINDFILES-055).

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_find_in_files::{FIND_RESULTS_WINDOW, FIND_WINDOW};
use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_NEXT, FIND_PREVIOUS, FindShell, SEARCH, SKIP_FILE, STOP, many_files, shop, value_at},
    replace_shell::{AFTER, BEFORE, REPLACE_ALL, REPLACE_NEXT, ReadOnlyFile, UNDO, UNDO_GLOBAL, has_run, on_disk},
    window_shell::{SET_CHOICE, SHOW, TEXT_BOX, WindowShell, bounds_of, button, check_box, click, click_at_once, list_row, press, type_text},
};

/// Opens the window on its second page (FINDFILES-001).
const SHOW_REPLACE: &str = "edit.replace-in-files";

/// The debug selector of the box with the new text.
const NEW_TEXT_BOX: &str = "find-window-new-text";

/// The debug selector of the button that opens the list of earlier new texts.
const NEW_TEXT_LIST_BUTTON: &str = "find-window-new-text-list-button";

/// The buttons of the second page that the first one does not have, in their order.
const REPLACE_BUTTONS: [&str; 2] = [REPLACE_NEXT, REPLACE_ALL];

/// Returns the shell with the solution of [`shop`] open, its window "Find and Replace" on the second page, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    let outcome = windows.shell.run(SHOW_REPLACE, &[]);
    let find_window = windows.floating_window().ok_or_else(|| format!("{SHOW_REPLACE} opened no window: {outcome:?}"))?;
    Ok((windows, find_window, files))
}

/// Types `text` into the box for the search text and `new_text` into the one below it.
fn type_both(find_window: &mut VisualTestContext, text: &str, new_text: &str) {
    for (text_box, typed) in [(TEXT_BOX, text), (NEW_TEXT_BOX, new_text)] {
        click(find_window, text_box);
        press(find_window, "ctrl-a delete");
        type_text(find_window, typed);
    }
}

/// Returns whether each of the buttons of the second page is enabled.
fn enabled(windows: &WindowShell) -> [Value; 5] {
    [FIND_PREVIOUS, FIND_NEXT, SKIP_FILE, REPLACE_NEXT, REPLACE_ALL].map(|command| value_at(&windows.control(command), "/isEnabled").clone())
}

/// Covers FINDFILES-001 and FINDFILES-002: its shortcut opens the window on the second page, and Find in Files shows the first page of the same window.
#[test]
fn replace_in_files_when_its_shortcut_is_pressed_should_open_the_second_page_of_the_window() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));

    // Act
    press(&mut windows.main, "ctrl-shift-h");

    // Assert
    assert!(windows.is_open(FIND_WINDOW));
    assert_eq!(windows.find_window("page"), "replace");
    let window_count = windows.shell.context.windows().len();
    windows.shell.run(SHOW, &[]);
    assert_eq!(windows.find_window("page"), "find");
    windows.shell.run(SHOW_REPLACE, &[]);
    assert_eq!((windows.find_window("page"), windows.shell.context.windows().len()), (json!("replace"), window_count));
}

/// Covers FINDFILES-003 and FINDFILES-004: the second page has the box for the new text below the search text, Preserve case below the other options, and the
/// two buttons in the last row. All of them work, and the first page has none of them.
#[test]
fn window_when_on_the_second_page_should_have_the_controls_for_replacing() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");

    // Act
    let controls = windows.find_window("controls").as_array().cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = controls.iter().map(|control| json!([control["kind"], control["id"], control["text"], control["isImplemented"]])).collect();
    let expected = [
        json!(["page", "find", "Find in Files", true]),
        json!(["page", "replace", "Replace in Files", true]),
        json!(["textBox", "text", "Find", true]),
        json!(["textBox", "newText", "Replace", true]),
        json!(["checkBox", "matchCase", "Match case", true]),
        json!(["checkBox", "matchWholeWord", "Match whole word", true]),
        json!(["checkBox", "useRegularExpressions", "Use regular expressions", true]),
        json!(["checkBox", "preserveCase", "Preserve case", true]),
        json!(["dropDownBox", "lookIn", "Look in", true]),
        json!(["button", FIND_NEXT, "Find Next", true]),
        json!(["button", REPLACE_NEXT, "Replace Next", true]),
        json!(["button", REPLACE_ALL, "Replace All", true]),
    ];
    let shown: Vec<&Value> = listed.iter().filter(|control| expected.contains(control)).collect();
    assert_eq!(shown, expected.iter().collect::<Vec<_>>(), "all controls: {listed:?}");
    let [text, new_text] = [TEXT_BOX, NEW_TEXT_BOX].map(|text_box| bounds_of(&mut find_window, text_box));
    let [case, preserve] = ["matchCase", "preserveCase"].map(|option| bounds_of(&mut find_window, check_box(option)));
    let [find_next, replace_next, replace_all] = [FIND_NEXT, REPLACE_NEXT, REPLACE_ALL].map(|command| bounds_of(&mut find_window, button(command)));
    assert!(text.bottom() <= new_text.top() && new_text.bottom() <= case.top() && case.bottom() <= preserve.top(), "{text:?}, {new_text:?}, {case:?}");
    assert_eq!(text.size, new_text.size);
    assert!(find_next.bottom() <= replace_next.top() && replace_next.top() == replace_all.top(), "{find_next:?}, {replace_next:?}, {replace_all:?}");
    assert!(replace_next.right() <= replace_all.left(), "{replace_next:?}, {replace_all:?}");
    click(&mut find_window, "find-window-page-find");
    let on_first_page = ["newText", "preserveCase", REPLACE_NEXT, REPLACE_ALL].map(|id| windows.control(id));
    assert_eq!((windows.find_window("page"), on_first_page), (json!("find"), [(); 4].map(|()| Value::Null)));
}

/// Covers FINDFILES-002: both pages share the text and the settings.
#[test]
fn page_when_the_other_one_is_chosen_should_keep_the_text_and_the_options() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut find_window = windows.open_find_window();
    type_text(&mut find_window, "Total");
    click(&mut find_window, check_box("matchWholeWord"));

    // Act
    click(&mut find_window, "find-window-page-replace");

    // Assert
    assert_eq!((windows.find_window("page"), windows.find_window("text")), (json!("replace"), json!("Total")));
    assert_eq!(windows.control("matchWholeWord")["isChecked"], true);
    click(&mut find_window, NEW_TEXT_BOX);
    type_text(&mut find_window, "Sum");
    click(&mut find_window, "find-window-page-find");
    click(&mut find_window, "find-window-page-replace");
    assert_eq!((windows.find_window("text"), windows.find_window("newText")), (json!("Total"), json!("Sum")));
}

/// Covers FINDFILES-004: without a search text nothing can be started. Without a new text it can, and deletes the matches.
#[test]
fn buttons_when_a_text_is_empty_should_need_only_the_search_text() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    click(&mut find_window, NEW_TEXT_BOX);
    type_text(&mut find_window, "Sum");
    let without_text = enabled(&windows);
    for command in REPLACE_BUTTONS {
        click(&mut find_window, button(command));
    }
    windows.shell.settle();
    let untouched = on_disk(&files.path("Shop/App/Cart.cs"));

    // Act
    type_both(&mut find_window, "Total ", "");

    // Assert
    assert_eq!((without_text, untouched.as_str()), ([false; 5].map(Value::from), BEFORE));
    assert_eq!(enabled(&windows), [true; 5].map(Value::from));
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), "one here\n");
}

/// Covers FINDFILES-004, FINDFILES-053 and FINDFILES-059: with the box for the new text left empty, Replace All deletes every match, in open and in closed
/// files. Nothing asks first, and one Undo brings all of them back.
#[test]
fn replace_all_when_the_new_text_is_empty_should_delete_every_match_and_undo_should_bring_them_back() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let [open, closed, other] = ["Shop/App/Cart.cs", "Shop/Library/Price.cs", "Outside/Shared.cs"].map(|name| files.path(name));
    windows.shell.open(&open);
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "ctrl-a delete");
    type_text(&mut find_window, "Total ");
    let texts = || [&open, &closed, &other].map(|path| windows.shell.text_of(path));
    let (new_text, can_replace) = (windows.find_window("newText"), REPLACE_BUTTONS.map(|command| windows.control(command)["isEnabled"].clone()));

    // Act
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();
    let deleted = (texts(), windows.shell.is_asking());
    let undone = windows.shell.run(UNDO_GLOBAL, &[]);

    // Assert
    assert_eq!((new_text, can_replace), (json!(""), [true; 2].map(Value::from)));
    assert_eq!(deleted, (["one here\n"; 3].map(str::to_owned), false));
    assert!(has_run(&undone) && !windows.shell.is_asking(), "{undone:?}");
    assert_eq!(texts(), [BEFORE; 3]);
}

/// Covers FINDFILES-004, FINDFILES-050 and FINDFILES-059: the same for Replace Next, which deletes the selected match, and for the Undo of that one step.
#[test]
fn replace_next_when_the_new_text_is_empty_should_delete_the_selected_match() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let path = files.path("Outside/Shared.cs");
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "ctrl-a delete");
    type_text(&mut find_window, "Total ");
    click(&mut find_window, button(REPLACE_NEXT));
    windows.shell.settle();
    let selected = windows.shell.selected_text();

    // Act
    click(&mut find_window, button(REPLACE_NEXT));
    windows.shell.settle();

    // Assert
    assert_eq!(selected, "Total ");
    assert_eq!((windows.shell.text_of(&path).as_str(), windows.shell.is_asking()), ("one here\n", false));
    windows.shell.activate(&path);
    windows.shell.run(UNDO, &[]);
    assert_eq!(windows.shell.text_of(&path), BEFORE);
}

/// Covers FINDFILES-017: an expression that is not valid disables the buttons of this page as well, and nothing is replaced.
#[test]
fn buttons_when_the_expression_is_not_valid_should_be_disabled() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    type_both(&mut find_window, "(Total", "Sum");

    // Act
    click(&mut find_window, check_box("useRegularExpressions"));
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();

    // Assert
    assert_eq!(enabled(&windows), [false; 5].map(Value::from));
    assert!(windows.find_window("message").as_str().is_some_and(|text| !text.trim().is_empty()));
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), BEFORE);
}

/// Covers FINDFILES-030, FINDFILES-031, FINDFILES-051 and FINDFILES-057: Replace All uses what the window shows and leaves it open. The results' window names
/// both texts and the options, and its last line has the number of replacements.
#[test]
fn replace_all_when_clicked_should_replace_and_show_the_results_and_keep_the_window() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    type_both(&mut find_window, "total", "sum");
    for option in ["matchWholeWord", "preserveCase"] {
        click(&mut find_window, check_box(option));
    }

    // Act
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();

    // Assert
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), AFTER);
    assert!(windows.is_open(FIND_WINDOW) && windows.is_open(FIND_RESULTS_WINDOW));
    assert_eq!(windows.title_of(FIND_RESULTS_WINDOW), "Replace \"total\" with \"sum\"");
    assert_eq!(windows.results_window("description"), "Replace all \"total\" with \"sum\", Match whole word, Preserve case, Entire solution");
    assert_eq!(windows.results_window("summary"), "Matching lines: 6  Matching files: 6  Total files searched: 6  Replacements: 6");
    let rows = windows.rows();
    assert!(rows.iter().filter(|row| row["kind"] == "result").all(|row| row["code"] == "one Sum here"), "{rows:?}");
}

/// Covers FINDFILES-004, FINDFILES-006 and FINDFILES-050: Find Next is the default button of this page, so Enter replaces nothing, in either box.
#[test]
fn enter_when_pressed_on_the_second_page_should_find_the_next_match_and_replace_nothing() {
    for text_box in [TEXT_BOX, NEW_TEXT_BOX] {
        // Arrange
        let (windows, mut find_window, files) = opened().expect("the shell can be set up");
        type_both(&mut find_window, "Total", "Sum");
        click(&mut find_window, text_box);

        // Act
        press(&mut find_window, "enter");
        windows.shell.settle();

        // Assert
        assert_eq!(windows.shell.selected_text(), "Total", "{text_box}");
        assert_eq!(windows.shell.text_of(&files.path("Outside/Shared.cs")), BEFORE, "{text_box}");
        assert!(windows.is_open(FIND_WINDOW), "{text_box}");
    }
}

/// Covers FINDFILES-004 and FINDFILES-050: the button replaces the selected match with what the window shows.
#[test]
fn replace_next_when_clicked_twice_should_replace_the_first_match() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    type_both(&mut find_window, "Total", "Sum");
    let changed = |opened_windows: &WindowShell| ["Outside/Shared.cs", "Shop/App/Cart.cs"].map(|name| opened_windows.shell.text_of(&files.path(name)) == AFTER);

    // Act
    click(&mut find_window, button(REPLACE_NEXT));
    windows.shell.settle();
    let after_one = changed(&windows);
    click(&mut find_window, button(REPLACE_NEXT));
    windows.shell.settle();

    // Assert
    assert_eq!((after_one, changed(&windows)), ([false, false], [true, false]));
    assert!(windows.is_open(FIND_WINDOW));
}

/// Covers FINDFILES-051 and FINDFILES-057: while the replacement runs, the button is "Stop Replace" and ends it. Afterwards it is "Replace All" again.
#[test]
fn replace_all_button_when_a_replacement_runs_should_stop_it() {
    // Arrange
    let files = many_files(100);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(SHOW_REPLACE, &[]);
    let mut find_window = windows.floating_window().expect("the window opens");
    let place = bounds_of(&mut find_window, button(REPLACE_ALL));
    let started = windows.shell.start_replacing(REPLACE_ALL, ("Total", "Sum"), &[]);
    let found = windows.shell.run_until_something_is_found();
    let (while_running, replace_button) = (windows.control(STOP), windows.control(REPLACE_ALL));
    let place_of_stop = bounds_of(&mut find_window, button(STOP));

    // Act
    click_at_once(&mut find_window, button(STOP));
    windows.shell.settle();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert_eq!(value_at(&found, "/search/status"), "running");
    assert_eq!((&while_running["text"], &while_running["isEnabled"], replace_button), (&json!("Stop Replace"), &json!(true), Value::Null));
    assert_eq!(place_of_stop.origin, place.origin);
    assert_eq!(windows.shell.results()["search"]["status"], "stopped");
    assert_eq!((windows.control(STOP), &windows.control(REPLACE_ALL)["text"]), (Value::Null, &json!("Replace All")));
}

/// Covers FINDFILES-031 and FINDFILES-055: a file that could not be written is named in the results' window, so that nobody takes the replacement for complete.
#[test]
fn results_window_when_a_file_could_not_be_written_should_name_it() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let protected = files.path("Shop/Library/Price.cs");
    let _read_only = ReadOnlyFile::new(&protected).expect("the file can be protected");
    type_both(&mut find_window, "Total", "Sum");

    // Act
    click(&mut find_window, button(REPLACE_ALL));
    windows.shell.settle();

    // Assert
    let state = windows.shell.state("find-in-files.results-window").to_string();
    assert_eq!(on_disk(&protected), BEFORE);
    assert!(state.contains("Price.cs"), "{state}");
    assert!(windows.results_window("summary").as_str().is_some_and(|line| line.ends_with("Replacements: 5")), "{state}");
}

/// Covers FINDFILES-003 and FINDFILES-007: the last 20 new texts are in a list of their own, the latest first, and one chosen there goes into the box.
#[test]
fn earlier_new_texts_when_one_is_chosen_should_put_it_into_the_box() {
    // Arrange
    let (windows, mut find_window, _files) = opened().expect("the shell can be set up");
    for index in 0..25 {
        windows.shell.replace("nowhere", &format!("new {index}"), &[]);
    }
    let earlier = windows.shell.state(SEARCH)["earlierNewTexts"].clone();

    // Act
    click(&mut find_window, NEW_TEXT_LIST_BUTTON);
    click(&mut find_window, list_row(2));

    // Assert
    assert_eq!(earlier, json!((5..25).rev().map(|index| format!("new {index}")).collect::<Vec<_>>()));
    assert_eq!(windows.find_window("newText"), "new 22");
    assert_eq!(windows.shell.state(SEARCH)["earlierTexts"], json!(["nowhere"]));
}

/// Covers FINDFILES-007 and ADR 0004: the new text, the earlier ones and Preserve case are kept over a restart, in registered settings with descriptions.
#[test]
fn replace_all_when_rustide_is_started_again_should_have_the_same_choices() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let shell = FindShell::with_settings(Some(folder.path()), 0).expect("the shell can be set up");
    shell.open_solution(&files);
    shell.replace("nowhere", "first", &[]);
    shell.replace("nowhere", "second", &[("preserveCase", "true")]);
    drop(shell);

    // Act
    let restarted = FindShell::with_settings(Some(folder.path()), 1).expect("the shell can be set up");

    // Assert
    let state = restarted.state(SEARCH);
    assert_eq!((&state["newText"], &state["earlierNewTexts"], &state["preserveCase"]), (&json!("second"), &json!(["second", "first"]), &json!(true)));
    let registered = restarted.context.read(SettingsRegistry::settings);
    for name in ["find-in-files.earlier-new-texts", "find-in-files.preserve-case"] {
        assert!(registered.iter().any(|(known, description)| *known == name && !description.trim().is_empty()), "{name}");
    }
}

/// Covers FINDFILES-061: the command of the controls changes the new text and Preserve case alone, replaces nothing, and refuses what makes no sense.
#[test]
fn set_choice_when_the_choice_belongs_to_replacing_should_change_only_that() {
    // Arrange
    let (windows, _find_window, files) = opened().expect("the shell can be set up");

    for (choice, value, expected) in
        [("newText", "Sum", json!(["Sum", false])), ("preserveCase", "true", json!(["Sum", true])), ("newText", "", json!(["", true]))]
    {
        // Act
        let outcome = windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{choice}");
        assert_eq!(json!([windows.find_window("newText"), windows.control("preserveCase")["isChecked"]]), expected, "{choice}");
    }
    let nonsense = windows.shell.run(SET_CHOICE, &[("choice", "preserveCase"), ("value", "perhaps")]);
    assert!(matches!(nonsense, CommandOutcome::Failed { .. }), "{nonsense:?}");
    assert_eq!((windows.control("preserveCase")["isChecked"].clone(), windows.find_window("text")), (json!(true), json!("")));
    assert_eq!(on_disk(&files.path("Shop/App/Cart.cs")), BEFORE);
}
