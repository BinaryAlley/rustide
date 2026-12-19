//! Integration tests for selecting entries in the Error List's window with the mouse, the keyboard and commands (ERRORLIST-025, THEMEDARK-217).

use gpui::{Modifiers, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{ActiveTheme, to_color};
use rustide_workspace::Severity;

use crate::error_list_shell::{
    ErrorListShell, ORDERS, SELECT, SELECT_ALL, SELECTION, bounds_of, click, click_with, homeless, is_in_view, look_of, numbered, press,
};

/// Returns the shell with the entries `error 1` to `error <count>`, and its window.
fn shell_with(count: u32) -> Result<(ErrorListShell, VisualTestContext), String> {
    let mut shell = ErrorListShell::with_entries(numbered(count))?;
    let window = shell.open_window();
    Ok((shell, window))
}

/// Returns the descriptions of the entries with the numbers `numbers`.
fn errors(numbers: impl IntoIterator<Item = u32>) -> Vec<String> {
    numbers.into_iter().map(|number| format!("error {number}")).collect()
}

/// Covers ERRORLIST-025: what clicks select, alone and with Ctrl and Shift held. Shift selects from the entry last clicked without it, as lists do everywhere.
#[test]
fn click_when_a_modifier_is_held_should_select_several() {
    let shift = Modifiers::shift();
    let control = Modifiers::control();
    let plain = Modifiers::none();
    // Arrange
    let cases = [
        ("one click", vec![(2, plain)], vec![2]),
        ("another row", vec![(2, plain), (4, plain)], vec![4]),
        ("Ctrl adds", vec![(2, plain), (4, control)], vec![2, 4]),
        ("Ctrl takes away", vec![(2, plain), (4, control), (2, control)], vec![4]),
        ("Ctrl on the only one", vec![(2, plain), (2, control)], vec![]),
        ("Shift downwards", vec![(2, plain), (4, shift)], vec![2, 3, 4]),
        ("Shift upwards", vec![(4, plain), (2, shift)], vec![2, 3, 4]),
        ("Shift turns around the same entry", vec![(3, plain), (5, shift), (1, shift)], vec![1, 2, 3]),
        ("Shift after Ctrl", vec![(1, plain), (3, control), (5, shift)], vec![3, 4, 5]),
        ("a plain click ends it", vec![(2, plain), (4, shift), (3, plain)], vec![3]),
    ];
    let (shell, mut window) = shell_with(6).expect("the shell can be set up");

    for (case, clicks, expected) in cases {
        // Act
        for (number, modifiers) in clicks {
            click_with(&mut window, shell.row_of(&format!("error {number}")), modifiers);
        }

        // Assert
        assert_eq!(shell.selected(), errors(expected), "case: {case}");
    }
}

/// Covers ERRORLIST-025: the keys, starting with `error 3` of six selected.
#[test]
fn press_when_the_list_has_the_focus_should_move_or_extend_the_selection() {
    // Arrange
    let cases = [
        ("down", vec![4]),
        ("up", vec![2]),
        ("home", vec![1]),
        ("end", vec![6]),
        ("down down down down", vec![6]),
        ("up up up up", vec![1]),
        ("shift-down", vec![3, 4]),
        ("shift-down shift-down shift-up", vec![3, 4]),
        ("shift-up shift-up", vec![1, 2, 3]),
        ("shift-up shift-down shift-down", vec![3, 4]),
        ("shift-end", vec![3, 4, 5, 6]),
        ("shift-home", vec![1, 2, 3]),
        ("shift-down down", vec![5]),
        ("pagedown", vec![6]),
        ("pageup", vec![1]),
        ("shift-pagedown", vec![3, 4, 5, 6]),
        ("ctrl-a", vec![1, 2, 3, 4, 5, 6]),
        ("ctrl-a end", vec![6]),
    ];
    let (shell, mut window) = shell_with(6).expect("the shell can be set up");

    for (keys, expected) in cases {
        click(&mut window, shell.row_of("error 3"));

        // Act
        press(&mut window, keys);

        // Assert
        assert_eq!(shell.selected(), errors(expected), "keys: {keys}");
    }
}

/// Covers ERRORLIST-025: with nothing selected, Down goes to the first entry, as in Solution Explorer.
#[test]
fn press_when_nothing_is_selected_should_select_the_first_entry() {
    // Arrange
    let (shell, mut window) = shell_with(6).expect("the shell can be set up");
    let before = shell.selected();

    // Act
    press(&mut window, "down");

    // Assert
    assert_eq!((before, shell.selected()), (Vec::new(), errors([1])));
}

/// Covers ERRORLIST-025: Page Down and Page Up go by what fits in the list, and the keys bring the entry into view.
#[test]
fn press_when_the_entry_is_not_in_view_should_scroll_to_it() {
    // Arrange
    let (shell, mut window) = shell_with(200).expect("the shell can be set up");
    click(&mut window, shell.row_of("error 1"));
    let mut visited = Vec::new();

    for keys in ["pagedown", "pagedown", "pageup", "end", "up", "home"] {
        // Act
        press(&mut window, keys);

        // Assert
        let selected = shell.selected();
        assert_eq!(selected.len(), 1, "keys: {keys}, selected: {selected:?}");
        assert!(is_in_view(&mut window, shell.row_of(&selected[0])), "keys: {keys}, {selected:?} cannot be seen");
        visited.push(selected[0].trim_start_matches("error ").parse::<usize>().expect("the entries are numbered"));
    }
    let [first_page, second_page, back, end, up, home] = <[usize; 6]>::try_from(visited).expect("six keys were pressed");
    assert!(first_page > 2 && second_page > first_page, "a page is more than a row: {first_page}, {second_page}");
    assert_eq!(second_page - first_page, first_page - 1, "each page is as long as the other");
    assert_eq!((back, end, up, home), (first_page, 200, 199, 1));
}

/// Covers ERRORLIST-025: Ctrl+A and its command take the entries shown and not those that are hidden.
#[test]
fn select_all_when_a_severity_is_hidden_should_leave_its_entries_out() {
    // Arrange
    let added = [homeless(Severity::Error, "error"), homeless(Severity::Warning, "warning"), homeless(Severity::Message, "message")];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();

    for is_by_key in [true, false] {
        shell.select("message", "only");
        shell.run("error-list.toggle-warnings", &[]);

        // Act
        if is_by_key {
            press(&mut window, "ctrl-a");
        } else {
            assert_eq!(shell.run(SELECT_ALL, &[]), CommandOutcome::Completed);
        }

        // Assert
        shell.run("error-list.toggle-warnings", &[]);
        assert_eq!(shell.selected(), ["error", "message"], "by key: {is_by_key}");
    }
}

/// Covers ERRORLIST-025 and AGENTS.md rule 22: what the mouse selects, a command selects too, without a window.
#[test]
fn select_entry_when_told_what_becomes_of_the_others_should_select_as_the_mouse_does() {
    // Arrange
    let cases = [
        (vec![(2, "only"), (4, "only")], vec![4]),
        (vec![(2, "only"), (4, "toggle")], vec![2, 4]),
        (vec![(2, "only"), (4, "toggle"), (2, "toggle")], vec![4]),
        (vec![(2, "only"), (4, "range")], vec![2, 3, 4]),
        (vec![(4, "only"), (2, "range")], vec![2, 3, 4]),
    ];
    let shell = ErrorListShell::with_entries(numbered(6)).expect("the shell can be set up");

    for (selections, expected) in cases {
        // Act
        let outcomes: Vec<CommandOutcome> = selections.iter().map(|(number, selection)| shell.select(&format!("error {number}"), selection)).collect();

        // Assert
        assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "selections: {selections:?}, outcomes: {outcomes:?}");
        assert_eq!(shell.selected(), errors(expected), "selections: {selections:?}");
    }
}

/// Covers ERRORLIST-061: without the argument the entry is selected alone; another word is refused and changes nothing.
#[test]
fn select_entry_when_the_selection_is_left_out_or_unknown_should_select_it_alone_or_fail() {
    // Arrange
    let shell = ErrorListShell::with_entries(numbered(3)).expect("the shell can be set up");
    shell.run(SELECT_ALL, &[]);
    let before = shell.selected();
    let id = shell.id_of("error 2");

    // Act
    let left_out = shell.run(SELECT, &[("entry", &id)]);
    let selected = shell.selected();
    let refused = ["", "Range", "all"].map(|selection| shell.run(SELECT, &[("entry", &shell.id_of("error 3")), (SELECTION, selection)]));

    // Assert
    assert_eq!(before, errors([1, 2, 3]));
    assert_eq!((left_out, selected), (CommandOutcome::Completed, errors([2])));
    for outcome in refused {
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "unexpected outcome: {outcome:?}");
    }
    assert_eq!(shell.selected(), errors([2]));
}

/// Covers ERRORLIST-025 and THEMEDARK-217: the look of a selected row with and without the focus, without a border, and no look for the row under the pointer.
#[test]
fn row_when_selected_or_under_the_pointer_should_have_the_look_of_the_spec() {
    // Arrange
    let (shell, mut window) = shell_with(3).expect("the shell can be set up");
    let colors = shell.context.read(|app| ActiveTheme::of(app).colors);
    let [row, other] = ["error 1", "error 2"].map(|text| shell.row_of(text));
    let plain = look_of(&mut window, row);

    // Act
    let position = bounds_of(&mut window, row).center();
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
    let under_pointer = look_of(&mut window, row);
    click(&mut window, row);
    let focused = look_of(&mut window, row);
    let not_selected = look_of(&mut window, other);
    shell.open_document(ORDERS);
    window.run_until_parked();
    let unfocused = look_of(&mut window, row);

    // Assert
    let filled = |color| (Some(to_color(color)), Some(to_color(color)));
    assert_eq!(under_pointer, plain, "a row under the pointer changed its look");
    assert_eq!(focused, filled(colors.highlight_fill), "selected, with the focus");
    assert_eq!(not_selected, plain, "another row");
    assert_eq!(unfocused, filled(colors.unfocused_selection_fill), "selected, without the focus");
}
