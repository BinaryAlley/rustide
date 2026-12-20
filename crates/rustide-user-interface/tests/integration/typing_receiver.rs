//! Integration tests for what gets the typed text in place of a text surface (QUICKFIND-037).

use std::{cell::RefCell, rc::Rc};

use gpui::{AppContext as _, EntityInputHandler as _, TestAppContext};
use rustide_user_interface::TypingReceiver;

/// Covers QUICKFIND-037: what an input method composes comes once, when it is complete, and until then only the method knows it.
#[test]
fn receive_when_a_text_is_composed_should_get_it_once_when_it_is_complete() {
    // Arrange
    let mut context = TestAppContext::single();
    let texts: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&texts);
    let receiver = context.new(|_| TypingReceiver::new(move |text, _| log.borrow_mut().push(text.to_owned())));
    let window = context.add_empty_window();

    // Act
    let marked = window.update(|drawn, app| {
        receiver.update(app, |this, input_context| {
            this.replace_text_in_range(None, "a", drawn, input_context);
            this.replace_and_mark_text_in_range(None, "\u{1F6D2}ka", None, drawn, input_context);
            let while_composing = this.marked_text_range(drawn, input_context);
            this.replace_text_in_range(None, "カ", drawn, input_context);
            this.replace_text_in_range(None, "", drawn, input_context);
            [while_composing, this.marked_text_range(drawn, input_context)]
        })
    });

    // Assert
    assert_eq!(marked, [Some(0..4), None]);
    assert_eq!(*texts.borrow(), ["a", "カ"]);
}

/// Covers QUICKFIND-037: a composition that is given up types nothing.
#[test]
fn receive_when_a_composition_is_given_up_should_get_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let texts: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = Rc::clone(&texts);
    let receiver = context.new(|_| TypingReceiver::new(move |text, _| log.borrow_mut().push(text.to_owned())));
    let window = context.add_empty_window();

    for ends_by_unmarking in [true, false] {
        // Act
        let marked = window.update(|drawn, app| {
            receiver.update(app, |this, input_context| {
                this.replace_and_mark_text_in_range(None, "ka", None, drawn, input_context);
                if ends_by_unmarking {
                    this.unmark_text(drawn, input_context);
                } else {
                    this.replace_and_mark_text_in_range(None, "", None, drawn, input_context);
                }
                this.marked_text_range(drawn, input_context)
            })
        });

        // Assert
        assert_eq!(marked, None, "ends by unmarking: {ends_by_unmarking}");
        assert_eq!(*texts.borrow(), Vec::<String>::new(), "ends by unmarking: {ends_by_unmarking}");
    }
}
