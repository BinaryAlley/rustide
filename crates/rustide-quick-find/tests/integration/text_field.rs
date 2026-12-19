//! Integration tests for the mouse in the search text of Quick Find (QUICKFIND-002).

use gpui::{Modifiers, point, px};
use serde_json::json;

use crate::{
    find_box::{TEXT, bounds_of, window},
    quick_find_shell::{QUICK_FIND, QuickFindShell},
};

/// Covers QUICKFIND-002: the text is drawn over the height of its box, so a click on it puts the caret there.
#[test]
fn search_text_when_clicked_at_its_start_should_put_the_caret_there() {
    for share_of_height in [0.25, 0.5, 0.75] {
        // Arrange
        let mut shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart one\n").expect("the file opens");
        shell.run(QUICK_FIND, &[]);
        let text = bounds_of(&mut shell, TEXT);
        let start = point(text.left() + px(7.0), text.top() + text.size.height * share_of_height);

        // Act
        window(&mut shell).simulate_click(start, Modifiers::none());
        shell.type_text("my ");

        // Assert
        assert_eq!(shell.active_box()["text"], json!("my cart"), "{share_of_height} of the height");
    }
}
