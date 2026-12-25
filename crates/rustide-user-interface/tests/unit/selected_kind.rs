//! Unit tests for [`SelectedKind`].

use std::rc::Rc;

use gpui::{AppContext as _, Hsla, TestAppContext, px};

use crate::{SelectedKind, TextField, TextFieldStyle, ToolWindowId, text_field_in_use::TextFieldInUse, tool_window_in_use::ToolWindowInUse};

/// The style of the text field.
const STYLE: TextFieldStyle =
    TextFieldStyle { caret: Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }, caret_width: px(1.0), selection: Hsla { h: 0.6, s: 0.5, l: 0.3, a: 1.0 } };

/// A tool window that says which kind of item is selected.
const ANSWERING: ToolWindowId = ToolWindowId::new("answering");

/// A tool window that says nothing about it.
const SILENT: ToolWindowId = ToolWindowId::new("silent");

/// Covers MENUBAR-052: only the tool window that the user works in counts.
#[test]
fn current_when_the_user_works_in_different_places_should_go_by_the_tool_window_in_use() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| SelectedKind::add_tool_window(app, ANSWERING, Rc::new(|_| SelectedKind::File)));

    for (place, expected) in [(None, None), (Some(SILENT), None), (Some(ANSWERING), Some(SelectedKind::File))] {
        // Act
        let kind = context.update(|app| {
            match place {
                Some(id) => ToolWindowInUse::enter(app, id),
                None => ToolWindowInUse::leave(app),
            }
            SelectedKind::current(app)
        });

        // Assert
        assert_eq!(kind, expected, "case: {place:?}");
    }
}

/// Covers MENUBAR-024, MENUBAR-030 and REFS-020: what the kinds mean for the rows of the menus while no document is active.
#[test]
fn is_about_file_when_kinds_are_selected_should_hold_for_a_file_and_a_project_should_be_edited_as_one() {
    let cases = [
        (SelectedKind::File, [true, false]),
        (SelectedKind::Project, [false, true]),
        (SelectedKind::Reference, [false, true]),
        (SelectedKind::Other, [false, false]),
    ];

    for (kind, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(|app| {
            SelectedKind::add_tool_window(app, ANSWERING, Rc::new(move |_| kind));
            ToolWindowInUse::enter(app, ANSWERING);
        });

        // Act
        let answers = context.read(|app| [SelectedKind::is_about_file(app), SelectedKind::is_project_edited(app)]);

        // Assert
        assert_eq!(answers, expected, "case: {kind:?}");
    }
}

/// Covers MENUBAR-030: in a text field of the tool window the rows act on the text, so there is a Copy although a project is selected.
#[test]
fn is_project_edited_when_a_text_field_is_in_use_should_not_hold() {
    // Arrange
    let context = TestAppContext::single();
    let field = context.update(|app| app.new(|field_context| TextField::new("", STYLE, field_context)));
    context.update(|app| {
        SelectedKind::add_tool_window(app, ANSWERING, Rc::new(|_| SelectedKind::Project));
        ToolWindowInUse::enter(app, ANSWERING);
    });
    let before = context.read(SelectedKind::is_project_edited);

    // Act
    context.update(|app| TextFieldInUse::enter(app, field.downgrade()));

    // Assert
    assert_eq!([before, context.read(SelectedKind::is_project_edited)], [true, false]);
}
