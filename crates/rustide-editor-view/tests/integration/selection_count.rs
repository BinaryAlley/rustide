//! Integration tests for how much is selected, as the bottom bar and automation say it (specs/editor/selection-count.md).

use gpui::{px, size};
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_shell_on},
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// A name, a text, the anchor and the head of each selection in it, and how many characters and carets that makes.
type CountCase<'a> = (&'a str, &'a str, &'a [(usize, usize)], (u64, u64));

/// The setting that shows the item in the bottom bar.
const SHOW_SELECTION_COUNT: &str = "editor.show-selection-count";

/// The item in the bottom bar.
const ITEM: &str = "editor-selection-count";

/// Returns how many characters are selected in the active document of `fixture` and how many carets there are, as automation reads it.
fn counts(fixture: &EditorFixture) -> (Option<u64>, Option<u64>) {
    let state = fixture.state();
    let number = |name: &str| state.get(name).and_then(Value::as_u64);
    (number("selectedCharacterCount"), number("caretCount"))
}

/// Selects from `anchor` to `head` and draws.
fn select(shell: &mut SurfaceShell, anchor: usize, head: usize) {
    shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Covers SELCOUNT-001, SELCOUNT-002 and SELCOUNT-007: characters are counted, and not bytes, in all selections together.
#[test]
fn state_when_something_is_selected_should_say_how_many_characters_and_carets() {
    let cases: [CountCase<'_>; 7] = [
        ("nothing", "abcd", &[(2, 2)], (0, 1)),
        ("forwards", "abcd", &[(1, 3)], (2, 1)),
        ("backwards", "abcd", &[(3, 1)], (2, 1)),
        ("characters of several bytes", "a\u{e9}\u{1f600}b", &[(1, 7)], (2, 1)),
        ("a line break of one character", "a\nb", &[(0, 3)], (3, 1)),
        ("a line break of two characters", "a\r\nb", &[(0, 4)], (4, 1)),
        ("several selections and a caret", "abcdefgh", &[(0, 2), (3, 6), (7, 7)], (5, 3)),
    ];
    for (case, text, selections, (characters, carets)) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", text).expect("the file opens");

        // Act
        for (index, (anchor, head)) in selections.iter().enumerate() {
            let command = if index == 0 { "editor.set-selection" } else { "edit.insert-caret" };
            fixture.run(command, &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
        }

        // Assert
        assert_eq!(counts(&fixture), (Some(characters), Some(carets)), "{case}");
    }
}

/// Covers SELCOUNT-002: what of a rectangle is past the end of a line is no character.
#[test]
fn state_when_a_rectangle_reaches_past_a_line_end_should_count_only_the_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "abcdef\na\nabcdef\n").expect("the file opens");

    // Act
    fixture.run("editor.select-column-rectangle", &[("anchorLine", "1"), ("anchorColumn", "3"), ("headLine", "3"), ("headColumn", "6")]);

    // Assert
    assert_eq!(counts(&fixture), (Some(6), Some(3)));
}

/// Covers SELCOUNT-001 and SELCOUNT-003: the item is left of the caret position and as wide for everything as for nothing; with several carets it gets wider.
#[test]
fn selection_count_when_the_selection_grows_should_keep_its_place_and_width() {
    // Arrange
    let text = numbered_lines(2_000);
    let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
    let nothing = shell.window.debug_bounds(ITEM).expect("the item is shown by default");
    let position = shell.window.debug_bounds("editor-caret-position").expect("the caret position is shown");

    // Act
    select(&mut shell, 0, 5);
    let little = shell.window.debug_bounds(ITEM);
    shell.run("edit.select-all", &[]);
    let everything = shell.window.debug_bounds(ITEM);
    select(&mut shell, 0, 0);
    shell.run("edit.insert-caret", &[("anchor", "3"), ("head", "3")]);
    let several = shell.window.debug_bounds(ITEM).expect("the item is shown");

    // Assert
    assert_eq!((little, everything), (Some(nothing), Some(nothing)));
    assert!(nothing.right() <= position.left(), "left of the caret position");
    assert!(several.size.width > nothing.size.width, "{several:?} with two carets, {nothing:?} with one");
}

/// Covers SELCOUNT-003 and OVERWRITE-030: while a window gets narrower, the count is left out first, then the typing mode, and the rest of the bar stays.
#[test]
fn selection_count_when_the_window_gets_narrower_should_be_left_out_before_the_typing_mode() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");

    // Act
    let mut seen: Vec<(bool, bool, bool)> = (10_u8..=80)
        .rev()
        .map(|tens| {
            shell.window.simulate_resize(size(px(f32::from(tens) * 10.0), px(1_000.0)));
            shell.draw();
            let [count, mode, position] = [ITEM, "editor-typing-mode", "editor-caret-position"].map(|item| shell.window.debug_bounds(item).is_some());
            (count, mode, position)
        })
        .collect();
    seen.dedup();

    // Assert
    assert_eq!(seen, [(true, true, true), (false, true, true), (false, false, true)]);
}

/// Covers SELCOUNT-005: the state is about the pane with the focus, and changes with it; the editor in a peek view has its own counts.
#[test]
fn state_when_another_pane_or_a_peek_view_has_a_selection_should_be_about_its_own() {
    // Arrange
    let mut split = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    split.run("window.split-editor", &[]);
    select(&mut split, 0, 4);
    let lower = counts(&split.fixture);
    let (mut peeking, _service, _target) = peeking_shell_on("class Use { Target target; }\n").expect("the window can be set up");
    select(&mut peeking, 12, 12);
    peeking.run("edit.peek-definition", &[]);
    peeking.draw();

    // Act
    split.run("window.next-split-pane", &[]);
    peeking.run("edit.select-all", &[]);

    // Assert
    assert_eq!((lower, counts(&split.fixture)), ((Some(4), Some(1)), (Some(0), Some(1))));
    let inside = peek(&peeking.fixture)["editor"].clone();
    assert!(inside["selectedCharacterCount"].as_u64().unwrap_or_default() > 0, "{inside}");
    assert_eq!((counts(&peeking.fixture), &inside["caretCount"]), ((Some(0), Some(1)), &json!(1)));
}

/// Covers SELCOUNT-006: the setting shows and hides the item at once; automation reads the counts all the same.
#[test]
fn show_selection_count_when_changed_should_show_or_hide_the_item_at_once() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    select(&mut shell, 0, 3);

    // Act
    let seen: Vec<bool> = [false, true, false]
        .into_iter()
        .map(|is_on| {
            shell.fixture.choose_setting(SHOW_SELECTION_COUNT, json!(is_on));
            shell.draw();
            shell.window.debug_bounds(ITEM).is_some()
        })
        .collect();

    // Assert
    assert_eq!((seen, counts(&shell.fixture)), (vec![false, true, false], (Some(3), Some(1))));
    let listed = shell.fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let all = listed.as_array().cloned().unwrap_or_default();
    let setting = all.iter().find(|each| each["name"] == json!(SHOW_SELECTION_COUNT)).cloned().unwrap_or_default();
    assert_eq!((&setting["default"], &setting["page"]), (&json!(true), &json!("text-editor.general")));
    assert_eq!((&setting["label"], &setting["isForUserOnly"]), (&json!("Selections"), &json!(false)));
}
