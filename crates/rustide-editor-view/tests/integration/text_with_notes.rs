//! Integration tests for [`TextWithNotes`]: a text with notes beside its lines, held by the tab of a feature (GITLINK-040, GITLINK-041, GITLINK-044).

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Modifiers, MouseButton, ParentElement as _, Render, SharedString,
    Styled as _, Task, VisualTestContext, Window, div,
};
use rustide_commands::{CommandId, CommandOutcome, MenuItem};
use rustide_editor_view::{EditorView, MarginNote, MarginNoteActions, TextWithNotes};
use rustide_text::TextEncoding;
use rustide_user_interface::{DocumentEntry, DocumentView, TooltipView};
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::{comparison_document::status, editor_fixture::EditorFixture};

/// A tab that holds an editor with notes.
struct Holder {
    /// The editor.
    editor: Entity<EditorView>,
    /// What the document well keeps the tab as.
    path: PathBuf,
}

impl Focusable for Holder {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.editor.focus_handle(app)
    }
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

impl DocumentView for Holder {
    fn title(&self) -> SharedString {
        "Held".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> Value {
        Value::Null
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        Some(self.editor.clone().into())
    }
}

/// Returns `text` as a file has it.
fn file_of(text: &str) -> TextFile {
    TextFile { text: text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }
}

/// Opens a tab that holds an editor of `text` with a margin for notes.
///
/// # Errors
///
/// Returns why there is none.
fn hold(fixture: &EditorFixture, text: &str) -> Result<Entity<EditorView>, String> {
    let path = fixture.file("Sample.cs", "the file itself\n")?;
    let editor = fixture.context.update(|app| {
        let editor = TextWithNotes { path, text: file_of(text), destination: None }.create(app);
        let held = editor.clone();
        let holder = app.new(|_| Holder { editor: held, path: "held:1".into() });
        let entry = DocumentEntry::new(&holder, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        editor
    });
    fixture.wait_for_structure();
    Ok(editor)
}

/// Returns the text of `editor` and the line of its caret, from 0.
fn text_and_caret(fixture: &EditorFixture, editor: &Entity<EditorView>) -> Option<(String, usize)> {
    fixture.context.read(|app| editor.read(app).model().map(|model| (model.snapshot().to_text(), model.caret_line().get())))
}

/// Covers GITLINK-041: nobody can change the text, and the status bar says what to do instead.
#[test]
fn type_text_when_the_text_has_notes_should_change_nothing_and_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\n").expect("the editor is created");

    // Act
    fixture.type_text("x");

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\ntwo\n".to_owned(), 0)));
    let said = status(&fixture);
    assert!(said.contains("Sample.cs") && said.contains("Open the file to edit it"), "{said}");
}

/// Covers GITLINK-041: commands that move act on the text in the active tab.
#[test]
fn go_to_line_when_the_tab_is_active_should_move_in_its_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");

    // Act
    let outcome = fixture.run("edit.go-to-line", &[("line", "3")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(text_and_caret(&fixture, &editor).map(|(_, line)| line), Some(2));
}

/// Covers GITLINK-044: a feature learns which lines are in view, and hands its notes in while the editor is drawn, also in a very long text.
#[test]
fn set_margin_notes_when_the_text_is_very_long_should_draw_them_beside_the_lines_in_view() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, &"line\n".repeat(100_000)).expect("the editor is created");
    let mut window = fixture.open_window();
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "50000")]), CommandOutcome::Completed);
    fixture.wait_for_structure();
    let note = |line| MarginNote {
        lines: line..line + 1,
        link: "a1b2c3d4".into(),
        text: "A name that is much longer than the margin is wide".into(),
        end: "2026-01-02".into(),
    };

    // Act
    window.update(|_, app| editor.update(app, |view, context| view.set_margin_notes((0..100_000).map(note).collect(), context)));
    window.run_until_parked();

    // Assert
    let shown = fixture.context.read(|app| editor.read(app).shown_lines());
    assert!(shown.contains(&49_999) && shown.len() < 1_000, "{shown:?}");
}

/// Covers GITLINK-041: another text takes the place of the one that is there, and the caret stays in its line.
#[test]
fn take_text_with_notes_when_the_text_has_changed_should_show_it_with_the_caret_in_its_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "2")]), CommandOutcome::Completed);

    // Act
    fixture.context.update(|app| editor.update(app, |view, context| view.take_text_with_notes(file_of("one\n2\n"), context)));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\n2\n".to_owned(), 1)));
}

/// Gives `editor` two notes, one beside the first two lines and one without a link beside the third, whose actions write down what they are asked for.
fn with_actions(fixture: &mut EditorFixture, editor: &Entity<EditorView>) -> (VisualTestContext, Rc<RefCell<Vec<String>>>) {
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let note = |lines, link: &'static str| MarginNote { lines, link: link.into(), text: "Ada Example".into(), end: "2026-01-02".into() };
    let (linked, told, opened) = (Rc::clone(&asked), Rc::clone(&asked), Rc::clone(&asked));
    let actions = MarginNoteActions {
        open_link: Rc::new(move |line, _| linked.borrow_mut().push(format!("link {line}"))),
        tooltip: Rc::new(move |line, app| {
            told.borrow_mut().push(format!("tooltip {line}"));
            app.new(|_| TooltipView::wrapped("the whole note")).into()
        }),
        menu: Rc::new(move |line, _| {
            opened.borrow_mut().push(format!("menu {line}"));
            vec![MenuItem::Command(CommandId::new("edit.copy"))]
        }),
    };
    let mut window = fixture.open_window();
    window.update(|_, app| {
        editor.update(app, |view, context| {
            view.set_margin_note_actions(actions);
            view.set_margin_notes([note(0..2, "a1b2c3d4"), note(2..3, "")].into(), context);
        });
    });
    window.run_until_parked();
    (window, asked)
}

/// Covers GITLINK-043: a click on the link tells the feature the first line of the note and moves no caret, and one beside it is a press in the margin.
#[test]
fn set_margin_note_actions_when_the_link_is_clicked_should_open_it() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "4")]), CommandOutcome::Completed);
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let link = window.debug_bounds("editor-margin-link-1").expect("the link takes the pointer");
    let block = window.debug_bounds("editor-margin-note-1").expect("the note takes the pointer");

    // Act
    window.simulate_click(link.center(), Modifiers::none());
    window.run_until_parked();
    let after_the_link = (asked.borrow().clone(), text_and_caret(&fixture, &editor).map(|(_, line)| line));
    window.simulate_click(block.bottom_right() - gpui::point(gpui::px(2.0), gpui::px(2.0)), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(after_the_link, (vec!["link 0".to_owned()], Some(3)));
    assert_eq!(asked.borrow().len(), 1, "{asked:?}");
    assert!(block.size.height > link.size.height * 1.5, "the note is as high as its lines: {block:?}, {link:?}");
    assert!(window.debug_bounds("editor-margin-link-3").is_none(), "a note without a link has none");
}

/// Covers GITLINK-043: the right button beside any line of a note opens the menu that the feature has for the note.
#[test]
fn set_margin_note_actions_when_the_right_button_is_pressed_should_open_the_menu_of_the_note() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let block = window.debug_bounds("editor-margin-note-1").expect("the note takes the pointer");

    // Act
    window.simulate_mouse_down(block.bottom_right() - gpui::point(gpui::px(2.0), gpui::px(2.0)), MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!(*asked.borrow(), ["menu 0"]);
    assert!(window.debug_bounds("menu-0-row-0").is_some() && window.debug_bounds("menu-0-row-1").is_none(), "the menu has the row of the feature");
}

/// Covers GITLINK-043: resting on a note shows the tooltip of the feature, which is asked for only then.
#[test]
fn set_margin_note_actions_when_the_pointer_rests_on_a_note_should_show_its_tooltip() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\nfour\n").expect("the editor is created");
    let (mut window, asked) = with_actions(&mut fixture, &editor);
    let block = window.debug_bounds("editor-margin-note-3").expect("the note takes the pointer");
    let before = asked.borrow().len();

    // Act
    window.simulate_mouse_move(block.center(), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    // Assert
    assert_eq!((before, asked.borrow().first().cloned()), (0, Some("tooltip 2".to_owned())));
    assert!(window.debug_bounds("tooltip").is_some(), "the tooltip is drawn");
}
