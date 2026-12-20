//! Integration tests for the search text of Quick Find while a place is chosen that Find in Files searches: it never gets the red border (QUICKFIND-013).

use rustide_theme::ThemeColor;
use rustide_user_interface::to_color;
use serde_json::json;

use crate::quick_find_places::PlacesShell;

/// The color of the border (THEMEDARK-327), which `rustide-theme` tests.
const RED: ThemeColor = ThemeColor::rgb(0xFF, 0x99, 0xA4);

/// A text that none of the files has.
const NOWHERE: &str = "bicycle";

/// Returns whether something has a border in the red of a search text that finds nothing (THEMEDARK-327).
fn has_red_border(shell: &mut PlacesShell) -> bool {
    let color = to_color(RED);
    let quads = shell.shell.window.update(|drawn, _| drawn.painted_quads());
    // With square corners gpui paints a border as strips in its color, which have no widths.
    quads.iter().any(|quad| quad.border_color == color && (quad.border_widths.top.as_f32() > 0.0 || quad.background.as_solid() == Some(color)))
}

/// Covers QUICKFIND-013 and QUICKFIND-035: nothing in the document is red only while the document is searched, also after a step that found nothing anywhere.
#[test]
fn search_text_when_a_wider_place_has_no_match_should_have_no_red_border() {
    for place in ["all-open-documents", "current-project", "entire-solution"] {
        // Arrange
        let names = ["Shop/App/Price.cs", "Shop/App/Cart.cs"];
        let mut shell = PlacesShell::with_box(&names, NOWHERE, "current-document").expect("the workbench opens");
        let in_the_document = has_red_border(&mut shell);

        // Act
        shell.choose("place", place);
        let after_choosing = has_red_border(&mut shell);
        shell.run("quick-find.find-next", &[]);

        // Assert
        let after_a_step = has_red_border(&mut shell);
        assert_eq!((in_the_document, after_choosing, after_a_step), (true, false, false), "{place}");
        assert_eq!(shell.shown("Shop/App/Cart.cs", ["numberText"]), [json!("No matches")], "{place}");
        shell.choose("place", "current-document");
        assert!(has_red_border(&mut shell), "{place}: back in the document");
    }
}
