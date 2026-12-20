//! Integration tests for [`FileSearches`].

use std::{cell::RefCell, path::Path, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_user_interface::{FileSearchEnd, FileSearchOutcome, FileSearches};

/// Everybody who follows is told of every end, in the order in which they asked, and nobody of one that came before.
#[test]
fn report_when_searches_end_should_tell_every_follower() {
    // Arrange
    let context = TestAppContext::single();
    let told = Rc::new(RefCell::new(Vec::new()));
    let follow = |name: &'static str| {
        let noted = Rc::clone(&told);
        let note = Rc::new(move |end: FileSearchEnd<'_>, _: &mut App| {
            noted.borrow_mut().push((name, end.operation, end.outcome == FileSearchOutcome::NotFound));
        });
        context.update(|app| FileSearches::follow(app, note));
    };
    context.update(|app| FileSearches::report(app, 1, FileSearchOutcome::Stopped));
    follow("first");
    follow("second");

    // Act
    context.update(|app| {
        FileSearches::report(app, 2, FileSearchOutcome::WentTo(Path::new("Cart.cs")));
        FileSearches::report(app, 3, FileSearchOutcome::NotFound);
    });

    // Assert
    assert_eq!(told.take(), [("first", 2, false), ("second", 2, false), ("first", 3, true), ("second", 3, true)]);
}
