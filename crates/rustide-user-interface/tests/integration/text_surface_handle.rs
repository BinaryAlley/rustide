//! Integration tests for [`TextSurfaceHandle`]: it hands everything to the view it is of, whatever kind that is, and to nobody after the view is gone.

use std::{cell::Cell, ops::Range, path::Path, rc::Rc, sync::Arc};

use gpui::{AnyView, App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, TestAppContext, Window, div};
use rustide_commands::CommandId;
use rustide_editor::TextMarks;
use rustide_text::{Bias, ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{CornerBox, DocumentEntry, MarkNote, MarkWords, ScrollPlace, TextMarkKind, TextSurface, TextSurfaceFocus, TextSurfaceHandle};

use crate::fake_document_view::FakeDocumentView;

/// A kind of marks.
static KIND: TextMarkKind =
    TextMarkKind { id: "test.mark", order: 1, fill: |colors| colors.find_match, border: None, scroll_bar: None, text: None, margin_icon: None, line_bar: None };

/// A surface that writes down what it is asked to do.
struct FakeSurface {
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// What it was asked to do, in order.
    log: Vec<String>,
}

impl FakeSurface {
    /// Writes `entry` down and tells whoever follows the view.
    fn write(&mut self, entry: String, context: &mut Context<'_, Self>) {
        self.log.push(entry);
        context.notify();
    }
}

impl Focusable for FakeSurface {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeSurface {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

impl TextSurface for FakeSurface {
    fn text_snapshot(&self) -> Option<TextSnapshot> {
        Some(TextSnapshot::new("text", TextVersion::new(7)))
    }

    fn map_offset(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset> {
        (version == TextVersion::new(7) && bias == Bias::Right).then(|| ByteOffset::new(offset.get() + 1))
    }

    fn selected_range(&self) -> Option<Range<ByteOffset>> {
        Some(range(1, 2))
    }

    fn visible_range(&self) -> Option<Range<ByteOffset>> {
        Some(range(0, 4))
    }

    fn select_range(&mut self, selected: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        self.write(format!("select {}..{}", selected.start, selected.end), context);
    }

    fn show_range(&mut self, shown: Range<ByteOffset>, context: &mut Context<'_, Self>) {
        self.write(format!("show {}..{}", shown.start, shown.end), context);
    }

    fn scroll_place(&self) -> ScrollPlace {
        ScrollPlace::new(3.0, 5.0)
    }

    fn scroll_to_place(&mut self, place: ScrollPlace, context: &mut Context<'_, Self>) {
        self.write(format!("scroll {} {}", place.rows(), place.columns()), context);
    }

    fn set_marks(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>, context: &mut Context<'_, Self>) {
        self.write(format!("marks {} {:?}", kind.id, marks.map(|set| set.count())), context);
    }

    fn set_mark_words(&mut self, kind: &'static TextMarkKind, words: Option<MarkWords>, context: &mut Context<'_, Self>) {
        self.write(format!("words {} {:?}", kind.id, words.and_then(|told| told.after_line)), context);
    }

    fn set_mark_note(&mut self, kind: &'static TextMarkKind, note: Option<MarkNote>, context: &mut Context<'_, Self>) {
        self.write(format!("note {} {:?}", kind.id, note.map(|told| told.tooltip)), context);
    }

    fn set_corner_box(&mut self, corner_box: Option<CornerBox>, context: &mut Context<'_, Self>) {
        self.write(format!("box {corner_box:?}"), context);
    }

    fn focus(&mut self, target: TextSurfaceFocus, context: &mut Context<'_, Self>) {
        self.write(format!("focus {target:?}"), context);
    }
}

/// Returns the range from `start` to `end`.
fn range(start: usize, end: usize) -> Range<ByteOffset> {
    ByteOffset::new(start)..ByteOffset::new(end)
}

/// Asks `surface` for everything that it can do to the view.
///
/// # Panics
///
/// Panics when one mark is no list of marks, which makes the test fail.
#[expect(clippy::expect_used, reason = "marks that cannot be made must fail the test that needs them")]
fn do_everything(surface: &TextSurfaceHandle, app: &mut App) {
    let marks = TextMarks::new(Arc::from([range(1, 2)]), TextVersion::new(7)).expect("one range is in order");
    let focus_handle = app.focus_handle();
    let view = app.new(|_| FakeSurface { focus_handle: focus_handle.clone(), log: Vec::new() });
    surface.select_range(range(1, 3), app);
    surface.show_range(range(2, 4), app);
    surface.scroll_to_place(ScrollPlace::new(1.0, 2.0), app);
    surface.set_marks(&KIND, Some(marks), app);
    surface.set_mark_words(&KIND, Some(MarkWords { after_line: Some("late".into()), icon_tooltip: None, bar_tooltip: None }), app);
    surface.set_mark_note(&KIND, Some(MarkNote { icon: "error", tooltip: "here".into(), command: CommandId::new("test.note"), popup: None }), app);
    surface.set_marks(&KIND, None, app);
    surface.set_corner_box(Some(CornerBox { view: AnyView::from(view), focus_handle, key_context: "FakeBox" }), app);
    surface.set_corner_box(None, app);
    surface.focus(TextSurfaceFocus::Text, app);
}

#[test]
fn handle_when_the_view_is_there_should_pass_everything_on() {
    // Arrange
    let context = TestAppContext::single();
    let view = context.update(|app| app.new(|view_context| FakeSurface { focus_handle: view_context.focus_handle(), log: Vec::new() }));
    let surface = TextSurfaceHandle::new(&view);
    let count = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&count);
    let subscription = context.update(|app| surface.observe(app, Rc::new(move |_| counted.set(counted.get() + 1))));

    // Act
    context.update(|app| do_everything(&surface, app));

    // Assert
    let expected = [
        "select 1..3",
        "show 2..4",
        "scroll 1 2",
        "marks test.mark Some(1)",
        "words test.mark Some(\"late\")",
        "note test.mark Some(\"here\")",
        "marks test.mark None",
        "box Some(CornerBox { key_context: \"FakeBox\", .. })",
        "box None",
        "focus Text",
    ];
    context.read(|app| {
        assert_eq!(view.read(app).log, expected);
        assert_eq!(surface.text_snapshot(app).map(|snapshot| snapshot.version()), Some(TextVersion::new(7)));
        assert_eq!(surface.map_offset(ByteOffset::new(1), TextVersion::new(7), Bias::Right, app), Some(ByteOffset::new(2)));
        assert_eq!((surface.selected_range(app), surface.visible_range(app)), (Some(range(1, 2)), Some(range(0, 4))));
        assert_eq!(surface.scroll_place(app), Some(ScrollPlace::new(3.0, 5.0)));
    });
    assert!(subscription.is_some() && count.get() > 0 && surface.is_open());
    assert_eq!(surface.id(), view.entity_id());
}

#[test]
fn handle_when_the_view_is_gone_should_have_nothing_and_do_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let surface = context.update(|app| {
        let view = app.new(|view_context| FakeSurface { focus_handle: view_context.focus_handle(), log: Vec::new() });
        TextSurfaceHandle::new(&view)
    });

    // Act
    context.update(|app| do_everything(&surface, app));
    let subscription = context.update(|app| surface.observe(app, Rc::new(|_| {})));

    // Assert
    context.read(|app| {
        assert!(surface.text_snapshot(app).is_none() && surface.scroll_place(app).is_none());
        assert!(surface.selected_range(app).is_none() && surface.visible_range(app).is_none());
        assert!(surface.map_offset(ByteOffset::new(1), TextVersion::new(7), Bias::Right, app).is_none());
    });
    assert!(subscription.is_none() && !surface.is_open());
}

#[test]
fn text_surface_when_the_editor_shows_no_text_should_be_none() {
    // Arrange
    let context = TestAppContext::single();
    let entry = context.update(|app| {
        let view = app.new(|view_context| FakeDocumentView::new(Path::new("/work/image.png"), view_context));
        DocumentEntry::new(&view, app)
    });

    // Act
    let surface = context.read(|app| entry.text_surface(app).map(|taken| taken.is_some()));

    // Assert
    assert_eq!(surface, Ok(false));
}
