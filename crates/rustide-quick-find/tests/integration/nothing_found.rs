//! Integration tests for the red border of the search text when nothing is found or the expression is wrong (QUICKFIND-013, THEMEDARK-327). With the places
//! that are wider than the document there is none, which `rustide` tests with the feature that searches them.

use gpui::Quad;
use rustide_theme::ThemeColor;
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::{
    find_box::{TEXT, bounds_of, click, window},
    painted_border::has_border_around,
    quick_find_shell::{QUICK_FIND, QuickFindShell},
    replace_shell::QUICK_REPLACE,
};

/// The color of the border (THEMEDARK-327), which `rustide-theme` tests.
const RED: ThemeColor = ThemeColor::rgb(0xFF, 0x99, 0xA4);

/// The text of the document: three paragraphs, of which only the first has a cart.
const SHOP: &str = "cart one\n\nbag two\nbag three\n\nbox\n";

/// Returns whether the search text has the red border all around.
pub(crate) fn is_red(shell: &mut QuickFindShell) -> bool {
    let text = bounds_of(shell, TEXT);
    let (quads, scale): (Vec<Quad>, f32) = window(shell).update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    has_border_around(&quads, &text.scale(scale), to_color(RED), 1.5 * scale)
}

/// Returns a shell with [`SHOP`] and the box opened by `command`, whose search text is empty.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened(command: &'static str) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", SHOP)?;
    shell.run(command, &[]);
    shell.choose("text", "");
    Ok(shell)
}

/// Returns what the box shows as its number, or null.
fn number_text(shell: &QuickFindShell) -> Value {
    shell.active_box().get("numberText").cloned().unwrap_or_default()
}

/// Covers QUICKFIND-013: the border is red as soon as the typed text is nowhere, and goes away with the letter that was too much. An empty text has none.
#[test]
fn search_text_when_typing_finds_nothing_should_get_a_red_border() {
    for command in [QUICK_FIND, QUICK_REPLACE] {
        // Arrange
        let mut shell = opened(command).expect("the box opens");
        let mut seen = vec![is_red(&mut shell)];

        // Act
        for letter in ["c", "a", "x", "y"] {
            shell.type_text(letter);
            seen.push(is_red(&mut shell));
        }
        let while_red = (number_text(&shell), shell.status().contains("cax"));
        for _ in 0..2 {
            shell.press("backspace");
            seen.push(is_red(&mut shell));
        }

        // Assert
        assert_eq!(seen, [false, false, false, true, true, true, false], "{command}");
        assert_eq!(while_red, (json!("No matches"), false), "{command}");
    }
}

/// Covers QUICKFIND-013 and QUICKFIND-018: it stays while the focus is in the document, is there again when the box opens again, and goes away when an edit
/// brings the text.
#[test]
fn red_border_when_the_text_appears_in_the_document_should_go_away() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    shell.type_text("bicycle");
    let mut seen = vec![is_red(&mut shell)];
    shell.focus_document();
    seen.push(is_red(&mut shell));
    shell.press("escape");
    shell.place_caret(SHOP.len());
    shell.run(QUICK_FIND, &[]);
    shell.choose("text", "bicycle");
    seen.push(is_red(&mut shell));

    // Act
    shell.run("editor.insert-text", &[("text", "bicycle")]);

    // Assert
    seen.push(is_red(&mut shell));
    assert_eq!(seen, [true, true, true, false]);
}

/// Covers QUICKFIND-013 and QUICKFIND-015: a wrong expression has the same border, but its tooltip has the reason and there is no "No matches".
#[test]
fn search_text_when_the_expression_is_wrong_should_have_the_same_border() {
    // Arrange
    let mut shell = opened(QUICK_FIND).expect("the box opens");
    shell.choose("useRegularExpressions", "true");
    shell.choose("text", "c.rt");
    let before = is_red(&mut shell);

    // Act
    shell.choose("text", "(cart");

    // Assert
    assert_eq!((before, is_red(&mut shell)), (false, true));
    let shown = shell.active_box();
    assert!(shown["error"].is_string() && shown["numberText"] != "No matches", "{shown}");
    click(&mut shell, TEXT);
    shell.choose("useRegularExpressions", "false");
    assert_eq!((is_red(&mut shell), number_text(&shell)), (true, json!("No matches")), "as a plain text it is nowhere");
}

/// Covers QUICKFIND-013, QUICKFIND-034 and QUICKFIND-038: in the selection and in the current block it is red when the text is only elsewhere in the document.
#[test]
fn search_text_when_the_text_is_only_outside_of_the_place_should_get_a_red_border() {
    for place in ["selection", "current-block"] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.select(if place == "selection" { 10..27 } else { 12..12 });
        shell.run(QUICK_FIND, &[]);
        shell.choose("place", place);
        shell.choose("text", "bag");
        let before = is_red(&mut shell);

        // Act
        shell.choose("text", "cart");

        // Assert
        assert_eq!((before, is_red(&mut shell)), (false, true), "{place}");
        shell.choose("place", "current-document");
        assert!(!is_red(&mut shell), "{place}: the document has the text");
    }
}
