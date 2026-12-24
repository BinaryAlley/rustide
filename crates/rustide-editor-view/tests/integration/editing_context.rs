//! Integration tests for the settings of the page Text Editor > General that say what the bottom bar tells about the place and the file (OPTEDITOR-001).

use gpui::{Bounds, Pixels, px, size};
use serde_json::json;

use crate::{peek_definition::peeking_shell_on, text_surface_shell::SurfaceShell};

/// Whether the bottom bar tells about the place and the file at all.
const SHOW_EDITING_CONTEXT: &str = "editor.show-editing-context";

/// What the bottom bar tells: the setting of each item, and the item.
const ITEMS: [(&str, &str); 3] = [
    ("editor.show-caret-position", "editor-caret-position"),
    ("editor.show-indentation", "editor-indentation"),
    ("editor.show-line-endings", "editor-line-ending"),
];

/// Gives the setting `name` the value `value` and draws what came of it.
fn choose(shell: &mut SurfaceShell, name: &'static str, value: bool) {
    shell.fixture.choose_setting(name, json!(value));
    shell.draw();
}

/// Returns which of [`ITEMS`] are in view, in their order.
fn shown_items(shell: &mut SurfaceShell) -> [bool; 3] {
    ITEMS.map(|(_, item)| shell.window.debug_bounds(item).is_some_and(|bounds| bounds.size.width > px(0.0)))
}

/// Returns where the horizontal scroll bar and the bottom bar are.
fn bars(shell: &mut SurfaceShell) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
    Some((shell.window.debug_bounds("editor-horizontal-scroll-bar")?, shell.window.debug_bounds("editor-bottom-bar")?))
}

/// Covers EDITOR-046, EDITOR-047 and EDITOR-048: each item of the bottom bar goes and comes with its own setting, and the others stay.
#[test]
fn bottom_bar_when_the_setting_of_an_item_changes_should_show_the_others_still() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "one\n").expect("the document opens");
    let before = shown_items(&mut shell);

    for (index, (setting, item)) in ITEMS.into_iter().enumerate() {
        // Act
        choose(&mut shell, setting, false);
        let without = shown_items(&mut shell);
        choose(&mut shell, setting, true);

        // Assert
        let expected: Vec<bool> = (0..ITEMS.len()).map(|other| other != index).collect();
        assert_eq!(without.as_slice(), expected, "{item}");
        assert_eq!((before, shown_items(&mut shell)), ([true; 3], [true; 3]), "{item}");
    }
}

/// Covers EDITOR-041: without the editing context all three items are gone, whatever their own settings say, and the bar stays with the zoom box and the
/// horizontal scroll bar, which has their room.
#[test]
fn bottom_bar_when_the_editing_context_is_off_should_keep_the_zoom_box_and_the_scroll_bar() {
    // Arrange
    let mut shell = SurfaceShell::new("Wide.txt", &"x".repeat(1_000)).expect("the document opens");
    let (scroll_bar_with, bottom_bar_with) = bars(&mut shell).expect("the text does not fit");

    // Act
    choose(&mut shell, SHOW_EDITING_CONTEXT, false);
    let items = shown_items(&mut shell);
    let has_zoom_box = shell.window.debug_bounds("editor-zoom-box").is_some();
    let (scroll_bar, bottom_bar) = bars(&mut shell).expect("both bars stay");
    choose(&mut shell, SHOW_EDITING_CONTEXT, true);

    // Assert
    assert_eq!((items, has_zoom_box, bottom_bar), ([false; 3], true, bottom_bar_with));
    assert!(scroll_bar.size.width > scroll_bar_with.size.width, "{scroll_bar:?}, {scroll_bar_with:?}");
    assert_eq!((shown_items(&mut shell), bars(&mut shell)), ([true; 3], Some((scroll_bar_with, bottom_bar_with))));
}

/// Covers EDITOR-039 and EDITOR-041: in an editor so narrow that the horizontal scroll bar has no room beside the items, it has room in the bottom bar without
/// them.
#[test]
fn horizontal_scroll_bar_when_the_items_beside_it_go_should_use_their_room() {
    // Arrange
    let mut shell = SurfaceShell::new("Wide.txt", &"x".repeat(1_000)).expect("the document opens");
    let is_in_bottom_bar = |drawn: &mut SurfaceShell| bars(drawn).is_some_and(|(scroll_bar, bottom_bar)| scroll_bar.top() >= bottom_bar.top());
    let mut width = 1_600.0;
    while is_in_bottom_bar(&mut shell) && width > 100.0 {
        width -= 20.0;
        shell.window.simulate_resize(size(px(width), px(600.0)));
        shell.draw();
    }
    let place_with = is_in_bottom_bar(&mut shell);

    // Act
    choose(&mut shell, SHOW_EDITING_CONTEXT, false);

    // Assert
    assert_eq!((place_with, is_in_bottom_bar(&mut shell)), (false, true), "at a width of {width}");
}

/// Covers EDITOR-041, SELCOUNT-006 and OVERWRITE-031: how much is selected and that typing overwrites belong to the editing context, and go and come with it.
#[test]
fn bottom_bar_when_the_editing_context_is_off_should_not_tell_the_selection_and_the_typing_mode() {
    // Arrange
    let mut shell = SurfaceShell::new("Note.txt", "abcdef").expect("the document opens");
    shell.run("edit.toggle-overwrite-mode", &[]);
    shell.run("edit.select-all", &[]);

    // Act
    let seen = [true, false, true].map(|is_on| {
        choose(&mut shell, SHOW_EDITING_CONTEXT, is_on);
        ["editor-selection-count", "editor-typing-mode"].map(|item| shell.window.debug_bounds(item).is_some())
    });

    // Assert
    assert_eq!(seen, [[true; 2], [false; 2], [true; 2]]);
}

/// Covers EDITOR-041 and PEEK-005: the editor of a peek view follows the settings too.
#[test]
fn bottom_bar_of_a_peek_view_when_the_editing_context_is_off_should_have_no_items() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }\n").expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);

    // Act
    choose(&mut shell, SHOW_EDITING_CONTEXT, false);

    // Assert
    assert!(shell.window.debug_bounds("editor-embedded").is_some(), "the peek view is drawn");
    assert_eq!(shown_items(&mut shell), [false; 3], "neither the editor of the document nor the one inside it has them");
}
