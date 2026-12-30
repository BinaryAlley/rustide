//! Integration tests for a [`TextField`] that takes several lines (specs/shell/text-field.md, TEXTFIELD-020 to TEXTFIELD-026), such as the box for a commit
//! message (GITCHANGES-030), and for what stays as it is in a field with one line (TEXTFIELD-010, SESEARCH-008).

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashSet,
    fmt, iter, mem,
    ops::Range,
    rc::Rc,
    sync::{Arc, mpsc},
    time::Duration,
};

use gpui::{
    AppContext as _, Bounds, ClipboardItem, Context, DevicePixels, Entity, EntityInputHandler as _, Focusable as _, Font, FontId, FontMetrics, FontRun,
    GlyphId, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, LineLayout, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, NoopTextSystem,
    ParentElement as _, Pixels, PlatformTextSystem, Point, Render, RenderGlyphParams, ScrollDelta, ScrollEvent, ShapedGlyph, SharedString, Size, Styled as _,
    Subscription, TestAppContext, TestDispatcher, TextRenderingMode, TouchPhase, VisualTestContext, Window, div, point, px, size,
};
use rustide_user_interface::{TextField, TextFieldEvent, TextFieldStyle, UndoDirection};

/// The style the tests draw fields in.
const STYLE: TextFieldStyle =
    TextFieldStyle { caret: Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }, caret_width: px(1.0), selection: Hsla { h: 0.6, s: 0.5, l: 0.3, a: 1.0 } };

/// The height of a line of text.
const LINE_HEIGHT: f32 = 20.0;

/// The width of the field.
const WIDTH: f32 = 200.0;

/// The height of the field, which has room for five lines.
const HEIGHT: f32 = 100.0;

/// How many lines have room in the field.
const LINES_IN_VIEW: usize = 5;

/// What ends a line in a text on the clipboard (TEXTFIELD-020).
const LINE_END: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The scroll bar of a field whose text does not fit.
const SCROLL_BAR: &str = "text-field-scroll-bar";

/// A text system that lays text out as usual in tests, and notes which characters are drawn.
struct WatchedText {
    /// What lays the text out.
    shaped: NoopTextSystem,
    /// The characters that were drawn, by their code points.
    drawn: mpsc::Sender<u32>,
}

impl PlatformTextSystem for WatchedText {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.shaped.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.shaped.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        self.shaped.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.shaped.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.shaped.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Size<f32>> {
        self.shaped.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, character: char) -> Option<GlyphId> {
        self.shaped.glyph_for_char(font_id, character)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> gpui::Result<Bounds<DevicePixels>> {
        self.drawn.send(params.glyph_id.0).map_err(|_| fmt::Error)?;
        self.shaped.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(&self, params: &RenderGlyphParams, raster_bounds: Bounds<DevicePixels>) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.shaped.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut layout = self.shaped.layout_line(text, font_size, runs);
        for run in &mut layout.runs {
            let glyphs = mem::take(&mut run.glyphs).into_iter().map(|glyph| {
                let character = text.get(glyph.index..).and_then(|rest| rest.chars().next());
                ShapedGlyph { id: GlyphId(character.map_or(0, u32::from)), ..glyph }
            });
            run.glyphs = glyphs.collect();
        }
        layout
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.shaped.recommended_rendering_mode(font_id, font_size)
    }
}

/// Something that a user does with a field.
type Action = fn(&mut FieldWindow);

/// A view around a field, which takes the named keys, such as Tab, that the field does not use.
struct Owner {
    /// The field.
    field: Entity<TextField>,
    /// The keys that reached the owner.
    keys: Rc<RefCell<Vec<String>>>,
}

impl Render for Owner {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let keys = Rc::clone(&self.keys);
        div()
            .size_full()
            .text_size(px(13.0))
            .line_height(px(LINE_HEIGHT))
            .on_key_down(move |event: &KeyDownEvent, _, app| {
                let key = &event.keystroke.key;
                if key.chars().count() > 1 {
                    keys.borrow_mut().push(key.clone());
                    app.stop_propagation();
                }
            })
            .child(self.field.clone())
    }
}

/// A window that a field fills, with the focus in it.
struct FieldWindow {
    /// The field.
    field: Entity<TextField>,
    /// The window.
    window: VisualTestContext,
    /// What the field reported, in order.
    events: Rc<RefCell<Vec<TextFieldEvent>>>,
    /// The keys that reached the view around the field.
    keys: Rc<RefCell<Vec<String>>>,
    /// Keeps the events coming.
    _subscription: Subscription,
}

impl FieldWindow {
    /// Opens a window with a field that takes several lines and shows `text`.
    fn with_several_lines(text: &str) -> Self {
        Self::open(text, TextField::with_several_lines)
    }

    /// Opens a window with a field that has one line and shows `text`.
    fn with_one_line(text: &str) -> Self {
        Self::open(text, TextField::new)
    }

    /// Opens a window with a field showing `text` that takes several lines when `has_lines` says so.
    fn with(has_lines: bool, text: &str) -> Self {
        if has_lines { Self::with_several_lines(text) } else { Self::with_one_line(text) }
    }

    /// Opens a window with the field that `make` creates, showing `text`.
    fn open(text: &str, make: fn(&str, TextFieldStyle, &mut Context<'_, TextField>) -> TextField) -> Self {
        Self::open_in(TestAppContext::single(), text, make)
    }

    /// Opens a window in `context` with the field that `make` creates, showing `text`.
    fn open_in(mut context: TestAppContext, text: &str, make: fn(&str, TextFieldStyle, &mut Context<'_, TextField>) -> TextField) -> Self {
        let field = context.update(|app| app.new(|field_context| make(text, STYLE, field_context)));
        let (events, keys) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
        let recorded = Rc::clone(&events);
        let subscription = context.update(|app| app.subscribe(&field, move |_, event: &TextFieldEvent, _| recorded.borrow_mut().push(event.clone())));
        let owner = Owner { field: field.clone(), keys: Rc::clone(&keys) };
        let window_handle = context.add_window(|_, _| owner);
        let mut window = VisualTestContext::from_window(window_handle.into(), &context);
        window.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        window.update(|drawn, app| drawn.focus(&field.focus_handle(app), app));
        window.run_until_parked();
        Self { field, window, events, keys, _subscription: subscription }
    }

    /// Returns the text.
    fn text(&self) -> String {
        self.field.read_with(&self.window, |field, _| field.text().to_owned())
    }

    /// Returns the selected bytes.
    fn selection(&self) -> Range<usize> {
        self.field.read_with(&self.window, |field, _| field.selection())
    }

    /// Changes the field as its owner does.
    fn update(&mut self, change: impl FnOnce(&mut TextField, &mut Context<'_, TextField>)) {
        self.field.update(&mut self.window, change);
        self.window.run_until_parked();
    }

    /// Presses the keys `keys`, one after the other.
    fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Types `text`, in which each line break is the key Enter.
    fn type_lines(&mut self, text: &str) {
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                self.press("enter");
            }
            self.window.simulate_input(line);
        }
        self.window.run_until_parked();
    }

    /// Puts the caret at the byte `offset` with the keys, where every character before it has one byte.
    fn go_to(&mut self, offset: usize) {
        self.press("ctrl-a left");
        for _ in 0..offset {
            self.press("right");
        }
    }

    /// Presses and releases the left button at `position`, with `modifiers` held down.
    fn click(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_click(position, modifiers);
        self.window.run_until_parked();
    }

    /// Presses and releases the left button twice at `position`.
    fn double_click_at(&mut self, position: Point<Pixels>) {
        for click_count in [1, 2] {
            let modifiers = Modifiers::none();
            self.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
            self.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
        }
        self.window.run_until_parked();
    }

    /// Double-clicks at the start of the only line, whether it stands at the top of the field or in its middle.
    fn double_click(&mut self) {
        for y in [LINE_HEIGHT / 2.0, HEIGHT / 2.0] {
            self.double_click_at(point(px(5.0), px(y)));
        }
    }

    /// Returns where the boxes with the fill `color` are painted.
    fn boxes(&mut self, color: Hsla) -> Vec<Bounds<Pixels>> {
        self.window.update(|window, _| {
            let scale = window.scale_factor();
            let quads = window.painted_quads();
            let filled = quads.iter().filter(|quad| quad.background.as_solid() == Some(color));
            let boxes = filled.map(|quad| quad.bounds.map(|length| px(length.as_f32() / scale)));
            boxes.collect()
        })
    }

    /// Returns where the caret is painted.
    ///
    /// # Panics
    ///
    /// Panics when it is not painted, which makes the test fail.
    #[expect(clippy::panic, reason = "a caret that is not painted must fail the test that looks for it")]
    fn caret(&mut self) -> Bounds<Pixels> {
        let carets = self.boxes(STYLE.caret);
        let [caret] = carets.as_slice() else { panic!("there is one caret: {carets:?}") };
        *caret
    }

    /// Returns the point that puts the caret at the byte `offset` when it is clicked.
    fn point_of(&mut self, offset: usize) -> Point<Pixels> {
        self.go_to(offset);
        self.caret().center()
    }

    /// Returns the point in the row of the character at the byte `offset`, at the `share` of its width from its left edge.
    fn point_in(&mut self, offset: usize, share: f32) -> Point<Pixels> {
        self.go_to(offset);
        let left = self.caret();
        self.press("right");
        let width = self.caret().left() - left.left();
        point(left.left() + width * share, left.center().y)
    }

    /// Returns whether the caret is painted inside the field.
    fn is_caret_in_view(&mut self) -> bool {
        let caret = self.caret();
        caret.top() >= px(0.0) && caret.bottom() <= px(HEIGHT)
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> Option<String> {
        self.window.read_from_clipboard().and_then(|item| item.text())
    }
}

/// Returns `count` lines that are named after their place.
fn lines(count: usize) -> String {
    (0..count).map(|index| format!("line {index}")).collect::<Vec<_>>().join("\n")
}

/// Covers TEXTFIELD-010, TEXTFIELD-020 and SESEARCH-008: a field with several lines keeps the line breaks of a text however it comes in, all in the form that
/// Enter makes, and a field with one line has spaces there, as before.
#[test]
fn text_when_it_has_line_breaks_should_keep_them_only_in_a_field_with_several_lines() {
    // Arrange
    const TEXT: &str = "one\r\ntwo\rthree\nfour";
    let set: fn(&mut TextField, &mut Context<'_, TextField>) = |field, context| field.set_text(TEXT, context);
    let typed: fn(&mut TextField, &mut Context<'_, TextField>) = |field, context| field.type_text(TEXT, context);
    let pasted: fn(&mut TextField, &mut Context<'_, TextField>) = |field, context| {
        context.write_to_clipboard(ClipboardItem::new_string(TEXT.to_owned()));
        field.paste_clipboard(context);
    };

    for (has_lines, expected) in [(true, "one\ntwo\nthree\nfour"), (false, "one  two three four")] {
        let open = |text: &str| FieldWindow::with(has_lines, text);
        let mut texts = vec![open(TEXT).text()];
        for change in [set, typed, pasted] {
            let mut field = open("");

            // Act
            field.update(change);
            texts.push(field.text());

            // Assert
            assert_eq!(field.selection(), expected.len()..expected.len(), "the caret is at the end");
        }
        assert_eq!(texts, [expected; 4], "created, set, typed and pasted");
    }
}

/// Covers TEXTFIELD-010 and TEXTFIELD-020: Enter starts a new line at the caret in place of what is selected, and is a change like any other. In a field with
/// one line it still hands the text over.
#[test]
fn enter_when_pressed_should_start_a_line_or_submit_the_one_line() {
    // Arrange
    let mut several = FieldWindow::with_several_lines("onetwo");
    let mut one = FieldWindow::with_one_line("onetwo");

    // Act
    for field in [&mut several, &mut one] {
        field.go_to(3);
        field.press("shift-right enter");
    }

    // Assert
    assert_eq!((several.text(), several.selection()), ("one\nwo".to_owned(), 4..4));
    assert_eq!(*several.events.borrow(), [TextFieldEvent::Changed], "nothing is submitted");
    assert_eq!(*one.events.borrow(), [TextFieldEvent::Submitted("onetwo".to_owned())], "the text stays as it is");
}

/// Covers TEXTFIELD-010, TEXTFIELD-024, GITCHANGES-034, GITCHANGES-053 and SESEARCH-008: the keys that a field does not use reach the view around it. With
/// several lines those are Tab, Esc and Ctrl+Enter, and no longer Up and Down.
#[test]
fn keys_when_the_field_does_not_use_them_should_reach_the_view_around_it() {
    // Arrange
    let mut several = FieldWindow::with_several_lines("one\ntwo\nthree");
    let mut one = FieldWindow::with_one_line("one");

    // Act
    for field in [&mut several, &mut one] {
        field.press("up down tab shift-tab f4 left backspace");
    }
    let text = several.text();
    several.press("ctrl-enter escape");

    // Assert
    assert_eq!(*several.keys.borrow(), ["tab", "tab", "f4", "enter", "escape"]);
    assert_eq!(several.text(), text, "Ctrl+Enter and Esc change nothing");
    assert_eq!(*one.keys.borrow(), ["up", "down", "tab", "tab", "f4"]);
    assert_eq!((one.text(), one.selection()), ("oe".to_owned(), 1..1), "Up and Down do not move the caret of one line");
}

/// Covers TEXTFIELD-021: Up and Down move the caret by a line. It keeps its horizontal place while it passes shorter lines, and stays where it is on the first
/// line and on the last one. Shift selects.
#[test]
fn up_and_down_when_pressed_should_move_the_caret_by_a_line() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("aaaa\na\naaaa");
    let steps = [
        ("left up", 6..6),
        ("up", 3..3),
        ("up", 3..3),
        ("down", 6..6),
        ("down", 10..10),
        ("down", 10..10),
        ("up left up", 0..0),
        ("down down", 7..7),
        ("end shift-up", 6..11),
        ("shift-up", 4..11),
        ("shift-up", 4..11),
        ("shift-down", 6..11),
        ("down", 11..11),
    ];

    for (index, (keys, expected)) in steps.into_iter().enumerate() {
        // Act
        field.press(keys);

        // Assert
        assert_eq!(field.selection(), expected, "step {index}: {keys}");
    }
    assert_eq!(*field.events.borrow(), [], "moving the caret changes nothing");
}

/// Covers TEXTFIELD-021: in a line that wraps, Up and Down go through its rows, at the same horizontal place.
#[test]
fn up_and_down_when_a_line_wraps_should_go_through_its_rows() {
    // Arrange
    let mut field = FieldWindow::with_several_lines(&"x".repeat(90));
    field.go_to(80);
    let start = field.caret();

    // Act
    let going_up = ["up", "up"].map(|key| {
        field.press(key);
        field.caret()
    });
    field.press("down down");

    // Assert
    let [middle, upper] = going_up;
    assert!(start.top() > middle.top() && middle.top() > upper.top(), "row by row: {start:?}, {going_up:?}");
    assert!(going_up.iter().all(|caret| (caret.left() - start.left()).abs() < px(1.0)), "in the same column: {start:?}, {going_up:?}");
    assert_eq!(field.selection(), 80..80, "Down goes back the same way");
}

/// Covers TEXTFIELD-022 and EDITOR-050: Home goes to the first character that is not blank, then to the start, and back again. In a line of blanks it goes to
/// the start at once.
#[test]
fn home_when_the_line_starts_with_blanks_should_stop_at_the_text_first() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one\n    four\n   ");
    let steps = [("home", 13..13), ("up end", 12..12), ("home", 8..8), ("home", 4..4), ("home", 8..8), ("left left home", 8..8), ("end shift-home", 8..12)];

    for (index, (keys, expected)) in steps.into_iter().enumerate() {
        // Act
        field.press(keys);

        // Assert
        assert_eq!(field.selection(), expected, "step {index}: {keys}");
    }
}

/// Covers TEXTFIELD-020 and TEXTFIELD-022: in a line that wraps, Home and End go to the ends of the row with the caret, which is where a word starts.
#[test]
fn home_and_end_when_a_line_wraps_should_stay_in_the_row() {
    for (text, word) in [("word ".repeat(30), 5), ("x".repeat(150), 1)] {
        // Arrange
        let mut field = FieldWindow::with_several_lines(&text);
        field.go_to(62);
        let start = field.caret();

        // Act
        field.press("home");
        let (home, offset) = (field.caret(), field.selection().start);
        field.press("end");
        let end = field.caret();

        // Assert
        assert_eq!((home.top(), end.top()), (start.top(), start.top()), "text: {text}");
        assert!(home.left() < px(1.0) && end.left() > px(WIDTH * 0.75), "text: {text}, from {home:?} to {end:?}");
        assert!(offset > 0 && offset % word == 0, "a word is not divided: {offset}, text: {text}");
    }
}

/// Covers TEXTFIELD-022: Ctrl+Home and Ctrl+End go to the ends of the text, Page Up and Page Down go as many lines as have room. With Shift they select.
#[test]
fn keys_when_they_go_far_should_move_by_the_box_or_to_the_ends_of_the_text() {
    // Arrange
    let text = lines(30);
    let mut field = FieldWindow::with_several_lines(&text);
    let line_of = |shown: &FieldWindow| text.get(..shown.selection().end).unwrap_or_default().matches('\n').count();

    // Act
    field.press("ctrl-home");
    let at_start = field.selection();
    field.press("pagedown");
    let (one_page, is_in_view) = (line_of(&field), field.is_caret_in_view());
    field.press("pageup");
    let back = line_of(&field);
    field.press("ctrl-end");
    let at_end = field.selection();
    field.press("pageup");
    let page_before = line_of(&field);
    field.press("pagedown pagedown");
    let last = line_of(&field);
    field.press("ctrl-home shift-pagedown");
    let selected_page = field.selection();
    field.press("ctrl-shift-end");
    let selected_all = field.selection();
    field.press("ctrl-end ctrl-shift-home");

    // Assert
    assert_eq!((at_start, at_end), (0..0, text.len()..text.len()));
    assert!((LINES_IN_VIEW - 1..=LINES_IN_VIEW).contains(&one_page) && is_in_view, "a page has {one_page} lines");
    assert_eq!((back, page_before, last), (0, 29 - one_page, 29));
    assert_eq!((selected_page.start, text.get(..selected_page.end).unwrap_or_default().matches('\n').count()), (0, one_page));
    assert_eq!((selected_all, field.selection()), (0..text.len(), 0..text.len()));
}

/// Covers TEXTFIELD-001 and EDITOR-065: Ctrl+Backspace and Ctrl+Delete delete a word, or the line break where the line begins or ends.
#[test]
fn control_backspace_and_delete_when_pressed_should_delete_a_word() {
    // Arrange
    let cases = [
        ("ctrl-end ctrl-backspace", ("one two\n", 8..8)),
        ("ctrl-end home ctrl-delete", ("one two\n", 8..8)),
        ("ctrl-end home ctrl-backspace", ("one six", 4..4)),
        ("ctrl-home end ctrl-delete", ("one twosix", 7..7)),
    ];

    for (keys, (text, selection)) in cases {
        let mut field = FieldWindow::with_several_lines("one two\nsix");

        // Act
        field.press(keys);

        // Assert
        assert_eq!((field.text(), field.selection()), (text.to_owned(), selection), "case: {keys}");
    }
}

/// Covers TEXTFIELD-001 and EDITOR-065: at the end of a line Ctrl+Delete takes the next line's indentation along with the line break.
#[test]
fn control_delete_when_pressed_at_the_end_of_a_line_should_join_the_next_lines_text() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one\n   two three");

    // Act
    field.press("ctrl-home end ctrl-delete");

    // Assert
    assert_eq!((field.text(), field.selection()), ("onetwo three".to_owned(), 3..3));
}

/// Covers TEXTFIELD-001 and EDITOR-051: Ctrl+Left and Ctrl+Right go to the start of the word before or after the caret, and with Shift they select.
#[test]
fn control_left_and_right_when_pressed_should_go_by_words() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one two_b  three\nfour");
    let steps = [
        ("ctrl-home ctrl-right", 4..4),
        ("ctrl-right", 11..11),
        ("ctrl-left", 4..4),
        ("right ctrl-left", 4..4),
        ("ctrl-shift-right", 4..11),
        ("ctrl-end ctrl-left", 17..17),
    ];

    for (index, (keys, expected)) in steps.into_iter().enumerate() {
        // Act
        field.press(keys);

        // Assert
        assert_eq!(field.selection(), expected, "step {index}: {keys}");
    }
}

/// Covers TEXTFIELD-001 and TEXTFIELD-022: Home and End stay in the line of the caret, and Left, Right, Backspace and Delete go over the end of a line.
#[test]
fn keys_when_the_caret_is_at_the_end_of_a_line_should_go_on_in_the_next() {
    // Arrange
    let cases = [
        ("home", 5, ("one\ntwo\nsix", 4..4)),
        ("end", 5, ("one\ntwo\nsix", 7..7)),
        ("right", 3, ("one\ntwo\nsix", 4..4)),
        ("left", 4, ("one\ntwo\nsix", 3..3)),
        ("backspace", 4, ("onetwo\nsix", 3..3)),
        ("delete", 7, ("one\ntwosix", 7..7)),
    ];

    for (keys, start, (text, selection)) in cases {
        let mut field = FieldWindow::with_several_lines("one\ntwo\nsix");
        field.go_to(start);

        // Act
        field.press(keys);

        // Assert
        assert_eq!((field.text(), field.selection()), (text.to_owned(), selection), "case: {keys}");
    }
}

/// Covers TEXTFIELD-020: a line that is too long for the field goes on below, also without a space in it. The text does not get a line break from it, and Up
/// goes to the part above.
#[test]
fn render_when_a_line_is_too_long_should_wrap_it_at_the_width_of_the_field() {
    for text in ["word ".repeat(30), "x".repeat(150)] {
        // Arrange
        let text = text.trim_end();
        let mut field = FieldWindow::with_several_lines(text);

        // Act
        let mut rows = Vec::new();
        for width in [WIDTH, WIDTH * 2.0, WIDTH * 20.0] {
            field.window.simulate_resize(size(px(width), px(LINE_HEIGHT * 30.0)));
            field.press("ctrl-a left");
            let start = field.caret();
            field.press("ctrl-a right");
            let end = field.caret();
            assert!(end.right() <= px(width) && start.left() >= px(0.0), "width {width}: {start:?}, {end:?}");
            rows.push(((end.top() - start.top()) / px(LINE_HEIGHT)).round());
        }
        field.window.simulate_resize(size(px(WIDTH), px(LINE_HEIGHT * 30.0)));
        field.window.run_until_parked();
        field.press("up");

        // Assert
        assert!(rows[0] > rows[1] && rows[1] > rows[2] && rows[2] == 0.0, "rows below the first one: {rows:?}");
        assert!((1..text.len()).contains(&field.selection().start), "Up stays in the line: {:?}", field.selection());
        assert_eq!(field.text(), text);
    }
}

/// Covers TEXTFIELD-002: a click puts the caret at the letter under the pointer, in every line, an empty one and a wrapped one too. With Shift it selects.
#[test]
fn click_when_the_field_has_several_lines_should_put_the_caret_under_the_pointer() {
    // Arrange
    let text = format!("one\n\nthree {}", "x".repeat(40));
    let mut field = FieldWindow::with_several_lines(&text);

    for offset in [0, 2, 4, 8, 45] {
        let position = field.point_of(offset);
        field.press("ctrl-a right");

        // Act
        field.click(position, Modifiers::none());
        let clicked = field.selection();
        field.press("ctrl-a left");
        field.click(position, Modifiers::shift());

        // Assert
        assert_eq!(clicked, offset..offset, "at {position:?}");
        assert_eq!(field.selection(), 0..offset, "with Shift at {position:?}");
    }
    field.update(|shown, context| shown.set_text(&lines(30), context));
    field.press("ctrl-a right left left");
    let (scrolled, place) = (field.selection(), field.caret().center());
    field.press("home");
    field.click(place, Modifiers::none());
    assert_eq!(field.selection(), scrolled, "the text above is scrolled away");
    field.update(|shown, context| shown.set_text("one\ntwo", context));
    field.click(point(px(5.0), px(HEIGHT - 5.0)), Modifiers::none());
    assert!(field.selection().start >= 4, "below the text is its last line: {:?}", field.selection());
}

/// Covers TEXTFIELD-002: a click on the left half of a character puts the caret before it and one on the right half behind it, also for the last character of a
/// line and of the text. Right of a line it goes to the line's end.
#[test]
fn click_when_on_one_half_of_a_character_should_put_the_caret_at_that_side() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one\n\nsix");

    for offset in [0, 1, 2, 5, 7] {
        for (share, expected) in [(0.25, offset), (0.75, offset + 1)] {
            let position = field.point_in(offset, share);

            // Act
            field.click(position, Modifiers::none());

            // Assert
            assert_eq!(field.selection(), expected..expected, "{share} of the character at {offset}");
        }
    }
    for (row, end) in [(0.0, 3), (1.0, 4), (2.0, 8)] {
        field.click(point(px(WIDTH - 20.0), px(LINE_HEIGHT * (row + 0.5))), Modifiers::none());
        assert_eq!(field.selection(), end..end, "right of the text in row {row}");
    }
}

/// Covers TEXTFIELD-010 and TEXTFIELD-023: a click into a field without the focus puts the caret there when it has several lines, and selects all when it has
/// one.
#[test]
fn click_when_the_field_does_not_have_the_focus_should_select_only_the_one_line() {
    for (has_lines, expected) in [(true, 2..2), (false, 0..4)] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "text");
        let position = field.point_of(2);
        let shown = field.field.clone();
        let is_focused = |window: &mut VisualTestContext| window.update(|drawn, app| shown.focus_handle(app).is_focused(drawn));
        field.window.update(Window::blur);
        field.window.run_until_parked();
        let had_focus = is_focused(&mut field.window);

        // Act
        field.click(position, Modifiers::none());

        // Assert
        assert_eq!((had_focus, is_focused(&mut field.window)), (false, true), "several lines: {has_lines}");
        assert_eq!(field.selection(), expected, "several lines: {has_lines}");
    }
}

/// Covers TEXTFIELD-003: dragging selects from where the button went down to the pointer, over lines, and scrolls when the pointer leaves the box. After the
/// button is up the pointer selects nothing.
#[test]
fn drag_when_the_pointer_leaves_the_field_should_select_and_scroll() {
    // Arrange
    let mut field = FieldWindow::with_several_lines(&lines(30));
    let (from, to) = (field.point_of(2), field.point_of(9));
    field.press("ctrl-home");
    let (left, none) = (Some(MouseButton::Left), Modifiers::none());

    // Act
    field.window.simulate_mouse_down(from, MouseButton::Left, none);
    field.window.simulate_mouse_move(to, left, none);
    field.window.run_until_parked();
    let inside = field.selection();
    for step in 0..20_u8 {
        field.window.simulate_mouse_move(point(px(20.0 + f32::from(step)), px(HEIGHT + 40.0)), left, none);
        field.window.executor().advance_clock(Duration::from_millis(100));
        field.window.run_until_parked();
    }
    let below = field.selection();
    field.window.simulate_mouse_up(point(px(40.0), px(HEIGHT + 40.0)), MouseButton::Left, none);
    let is_in_view = field.is_caret_in_view();
    field.window.simulate_mouse_move(from, None, none);
    field.window.run_until_parked();

    // Assert
    assert_eq!(inside, 2..9);
    let lines_selected = field.text().get(..below.end).unwrap_or_default().matches('\n').count();
    assert!(below.start == 2 && lines_selected > LINES_IN_VIEW + 1, "it goes on below the box: {below:?}");
    assert!(is_in_view, "the text is scrolled along");
    assert_eq!(field.selection(), below, "nothing follows the pointer any more");
}

/// Covers TEXTFIELD-003 and EDITOR-060: a double click selects the word under the pointer.
#[test]
fn click_when_it_is_a_double_click_should_select_the_word() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one\ntwo_b, three");
    let position = field.point_of(6);

    // Act
    field.double_click_at(position);

    // Assert
    assert_eq!(field.selection(), 4..9);
}

/// Covers TEXTFIELD-003: a pasted tab stays in the text and is as wide as four spaces, wherever it stands.
#[test]
fn paste_when_the_text_has_tabs_should_keep_them_as_wide_as_four_spaces() {
    for (text, offset) in [("\ta", 1), ("a\tb", 2), ("one\n\t\tb", 6)] {
        // Arrange
        let mut field = FieldWindow::with_several_lines("");
        field.window.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        let mut spaces = FieldWindow::with_several_lines(&text.replace('\t', "    "));

        // Act
        field.press("ctrl-v");

        // Assert
        assert_eq!(field.text(), text);
        field.go_to(offset);
        let tabs_before = text.get(..offset).unwrap_or_default().matches('\t').count();
        spaces.go_to(offset + 3 * tabs_before);
        assert!((field.caret().left() - spaces.caret().left()).abs() < px(1.0), "case: {text:?}");
    }
}

/// Covers TEXTFIELD-025: a scroll bar is there only while the text is higher than the field, and stands right of the text. A field with one line has none.
#[test]
fn scroll_bar_when_the_text_gets_higher_than_the_field_should_appear() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("");
    let mut one = FieldWindow::with_one_line(&lines(30));

    // Act
    let is_shown = [4, 5, 6, 30, 3].map(|count| {
        field.update(|shown, context| shown.set_text(&lines(count), context));
        field.window.debug_bounds(SCROLL_BAR).is_some()
    });
    field.update(|shown, context| shown.set_text(&"word ".repeat(200), context));
    let bar = field.window.debug_bounds(SCROLL_BAR).expect("a wrapped line can be too high too");
    field.press("ctrl-a right");
    field.press("shift-up shift-up shift-up");
    let texts = field.boxes(STYLE.selection);

    // Assert
    assert_eq!(is_shown, [false, false, true, true, false]);
    assert_eq!((bar.right(), bar.top(), bar.bottom()), (px(WIDTH), px(0.0), px(HEIGHT)), "it stands at the right edge");
    assert!(!texts.is_empty() && texts.iter().all(|text| text.right() <= bar.left()), "the text ends before it: {texts:?}, {bar:?}");
    assert!(one.window.debug_bounds(SCROLL_BAR).is_none());
}

/// Covers TEXTFIELD-025: the line with the caret is always in view, whatever moved the caret there, and a shorter text in place of the old one
/// is shown from its top.
#[test]
fn render_when_the_caret_moves_out_of_view_should_scroll_to_it() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("");
    let up = ["up"; 12].join(" ");
    let down = ["down"; 12].join(" ");
    field.type_lines(&lines(12));
    let typed = field.caret();

    for keys in [&*up, &*down, "ctrl-a left", "ctrl-a right", "enter"] {
        // Act
        field.press(keys);

        // Assert
        let caret = field.caret();
        assert!(caret.top() >= px(0.0) && caret.bottom() <= px(HEIGHT), "after {keys}: {caret:?}");
    }
    assert!(typed.top() >= px(0.0) && typed.bottom() <= px(HEIGHT), "while typing: {typed:?}");
    field.press("ctrl-a backspace");
    field.type_lines("one\ntwo");
    assert!((field.caret().top() - px(LINE_HEIGHT)).abs() < px(2.0), "the second line is where it belongs: {:?}", field.caret());
}

/// Covers TEXTFIELD-025: when lines at the end go away, the text moves down, so that no room stays empty below it as long as there are lines above to show.
#[test]
fn render_when_the_text_gets_shorter_should_leave_no_empty_room_below_it() {
    // Arrange
    let mut field = FieldWindow::with_several_lines(&lines(20));
    field.press("ctrl-end");

    // Act
    let bottoms = [8, 6, 4].map(|count| {
        for _ in 0..count {
            field.press("shift-up");
        }
        field.press("shift-home delete");
        field.caret().bottom()
    });

    // Assert
    let [with_twelve_lines, with_six_lines, with_two_lines] = bottoms;
    assert!([with_twelve_lines, with_six_lines].iter().all(|bottom| *bottom > px(HEIGHT - LINE_HEIGHT)), "the last line is at the bottom: {bottoms:?}");
    assert!((with_two_lines - px(2.0 * LINE_HEIGHT)).abs() < px(2.0), "what fits starts at the top: {bottoms:?}");
}

/// Covers TEXTFIELD-026: of a long text only the rows in view are drawn, whether it has many lines or one that wraps into many rows, and wherever it is
/// scrolled to.
#[test]
fn render_when_the_text_is_long_should_draw_only_the_rows_in_view() {
    // Each row has characters that no other row has, so the characters drawn say which rows were.
    let characters = || (0..2_000_u32).filter_map(|index| char::from_u32(0x4E00 + index));
    let many_lines = characters().map(String::from).collect::<Vec<_>>().join("\n");
    let one_line = characters().flat_map(|character| [character; 25]).collect::<String>();

    for (case, text) in [("many lines", many_lines), ("one line", one_line)] {
        // Arrange
        let (sender, receiver) = mpsc::channel();
        let text_system = Arc::new(WatchedText { shaped: NoopTextSystem::new(), drawn: sender });
        let context = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, text_system);
        let mut field = FieldWindow::open_in(context, "", TextField::with_several_lines);

        // Act
        field.update(|shown, field_context| shown.set_text(&text, field_context));
        let mut drawn: HashSet<u32> = receiver.try_iter().collect();
        let at_first = drawn.len();
        field.press("ctrl-home");
        drawn.extend(receiver.try_iter());
        let at_both_ends = drawn.len();

        // Assert
        assert!((1..=2 * LINES_IN_VIEW + 4).contains(&at_first), "{case}: {at_first} rows");
        assert!(at_both_ends > at_first && at_both_ends <= 2 * at_first + 4, "{case}: {at_both_ends} rows at both ends");
    }
}

/// Covers TEXTFIELD-025: the wheel and the thumb of the scroll bar move the text, without moving the caret or changing anything.
#[test]
fn scroll_when_the_text_is_higher_than_the_field_should_show_the_other_lines() {
    for uses_wheel in [true, false] {
        // Arrange
        let mut field = FieldWindow::with_several_lines(&lines(30));
        field.press("ctrl-a right");
        let end = field.selection();
        let bar = field.window.debug_bounds(SCROLL_BAR).expect("the text does not fit");

        // Act
        if uses_wheel {
            let delta = ScrollDelta::Pixels(point(px(0.0), px(10_000.0)));
            let event = ScrollEvent {
                position: point(px(50.0), px(50.0)),
                delta,
                modifiers: Modifiers::none(),
                touch_phase: TouchPhase::Moved,
                ..ScrollEvent::default()
            };
            field.window.simulate_event(event);
        } else {
            let thumb = field.window.debug_bounds("text-field-scroll-thumb").expect("the bar has a thumb");
            field.window.simulate_mouse_down(thumb.center(), MouseButton::Left, Modifiers::none());
            field.window.simulate_mouse_move(point(bar.center().x, bar.top() - px(50.0)), Some(MouseButton::Left), Modifiers::none());
            field.window.simulate_mouse_up(point(bar.center().x, bar.top() - px(50.0)), MouseButton::Left, Modifiers::none());
        }
        field.window.run_until_parked();
        let after_scrolling = field.selection();
        field.click(point(px(1.0), px(5.0)), Modifiers::none());

        // Assert
        assert_eq!(after_scrolling, end, "with the wheel: {uses_wheel}");
        assert_eq!(field.selection(), 0..0, "the first line is at the top, with the wheel: {uses_wheel}");
        assert_eq!(*field.events.borrow(), [], "with the wheel: {uses_wheel}");
    }
}

/// Covers TEXTFIELD-020: what is copied over several lines has the line breaks of the operating system, and is the same when it is pasted.
#[test]
fn clipboard_when_several_lines_are_cut_and_pasted_should_keep_the_line_breaks() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("one\ntwo\nsix");
    field.go_to(1);
    field.press("shift-down shift-down");

    // Act
    field.press("ctrl-c");
    let copied = field.clipboard();
    field.press("ctrl-x");
    let cut = (field.clipboard(), field.text());
    field.press("ctrl-v");

    // Assert
    let lines = Some(["ne", "two", "s"].join(LINE_END));
    assert_eq!((&copied, cut), (&lines, (lines.clone(), "oix".to_owned())));
    assert_eq!((field.text(), field.selection()), ("one\ntwo\nsix".to_owned(), 9..9));
}

/// Covers TEXTFIELD-001, UNDOREDO-012 and UNDOREDO-030: each change over several lines is one step, which brings the text and the selection back as they were.
#[test]
fn undo_when_lines_were_typed_pasted_and_deleted_should_take_one_change_back_at_a_time() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("");
    let state = |changed: &FieldWindow| (changed.text(), changed.selection());
    let mut states = vec![state(&field)];
    for keys in ["a", "enter", "b", "shift-up ctrl-x", "ctrl-v", "enter", "backspace", "ctrl-a delete"] {
        field.press(keys);
        states.push(state(&field));
    }
    let steps = states.len() - 1;
    let (made, names) = field.field.read_with(&field.window, |shown, _| (shown.step_count(UndoDirection::Undo), shown.step_names(UndoDirection::Undo, 0..9)));

    // Act
    let undone: Vec<String> = (0..steps)
        .map(|_| {
            field.press("ctrl-z");
            field.text()
        })
        .collect();
    let redone: Vec<String> = (0..steps)
        .map(|_| {
            field.press("ctrl-y");
            field.text()
        })
        .collect();

    // Assert
    let texts: Vec<String> = states.iter().map(|(text, _)| text.clone()).collect();
    assert_eq!(made, steps, "each is a step of its own: {texts:?}");
    assert_eq!(names, ["Delete", "Delete", "New Line", "Paste", "Cut", "Typing", "New Line", "Typing"], "the last one first");
    assert_eq!(undone, texts.iter().rev().skip(1).cloned().collect::<Vec<_>>());
    assert_eq!(redone, texts.get(1..).unwrap_or_default());
    field.press("ctrl-z");
    assert_eq!(field.selection(), 0..field.text().len(), "what was selected before the last change is selected again");
}

/// Covers TEXTFIELD-003: the selection is drawn line by line, and in a field with one line as one box.
#[test]
fn render_when_several_lines_are_selected_should_fill_each_of_them() {
    // Arrange
    let mut several = FieldWindow::with_several_lines("one\nsomewhat longer\nsix");
    let mut one = FieldWindow::with_one_line("one somewhat longer six");

    // Act
    for field in [&mut several, &mut one] {
        field.press("ctrl-a");
    }

    // Assert
    let (mut boxes, of_one) = (several.boxes(STYLE.selection), one.boxes(STYLE.selection));
    boxes.sort_by(|above, below| f32::from(above.top()).total_cmp(&f32::from(below.top())));
    let [first, second, third] = boxes.as_slice() else { panic!("a box for each line: {boxes:?}") };
    assert!([first, second, third].iter().all(|line| line.left() == px(0.0) && line.size.height == px(LINE_HEIGHT)), "boxes: {boxes:?}");
    assert!(first.bottom() <= second.top() && second.bottom() <= third.top(), "one below the other: {boxes:?}");
    assert!(second.size.width > third.size.width, "as wide as their text: {boxes:?}");
    assert_eq!(of_one.len(), 1, "boxes: {of_one:?}");
}

/// Covers TEXTFIELD-001: an input method hears where the text it composes is, in the line it is in, and finds the character at a point there.
#[test]
fn input_method_when_it_composes_in_a_lower_line_should_be_told_the_place_there() {
    // Arrange
    let mut field = FieldWindow::with_several_lines("\u{1f600}one\ntwo");
    let shown = field.field.clone();
    let caret = field.caret();
    let element = Bounds::new(Point::default(), size(px(WIDTH), px(HEIGHT)));

    // Act
    let (place, character) = field.window.update(|window, app| {
        shown.update(app, |composing, context| {
            (composing.bounds_for_range(9..9, element, window, context), composing.character_index_for_point(caret.center(), window, context))
        })
    });
    field.window.update(|window, app| {
        shown.update(app, |composing, context| composing.replace_and_mark_text_in_range(None, "e\u{301}", Some(2..2), window, context));
        shown.update(app, |composing, context| composing.replace_text_in_range(None, "\u{e9}", window, context));
    });

    // Assert
    let place = place.expect("the text is drawn");
    assert!(
        (place.left() - caret.left()).abs() < px(1.0) && place.top() >= caret.top() - px(1.0) && place.bottom() <= caret.bottom() + px(1.0),
        "{place:?}, {caret:?}"
    );
    assert_eq!(character, Some(9), "counted as the input method counts");
    assert_eq!(field.text(), "\u{1f600}one\ntwo\u{e9}");
}

/// Covers SESEARCH-008: a field with one line draws it as before, in the middle of its height and without a second row, however long it is.
#[test]
fn render_when_the_field_has_one_line_should_center_it_and_not_wrap() {
    // Arrange
    let mut field = FieldWindow::with_one_line(&"word ".repeat(60));

    for keys in ["ctrl-a left", "ctrl-a right"] {
        // Act
        field.press(keys);

        // Assert
        let caret = field.caret();
        assert!((caret.center().y - px(HEIGHT / 2.0)).abs() < px(1.0), "after {keys}: {caret:?}");
        assert!(caret.left() >= px(0.0) && caret.right() <= px(WIDTH), "after {keys}: {caret:?}");
    }
}

/// Covers TEXTFIELD-001, UNDOREDO-012, UNDOREDO-016 and UNDOREDO-030: a text that a command puts into a field, which goes on showing the same thing, is one
/// step under the command's name after those of the user. The same text again is none.
#[test]
fn replace_text_when_a_command_calls_it_should_be_one_step_that_undo_takes_back() {
    for has_lines in [true, false] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "");
        field.window.simulate_input("typed");
        field.press("shift-left");
        let names = |shown: &FieldWindow| shown.field.read_with(&shown.window, |read, _| read.step_names(UndoDirection::Undo, 0..9));
        let typed = names(&field);

        // Act
        for _ in 0..2 {
            field.update(|shown, context| shown.replace_text("from a command", "Set Commit Message", context));
        }
        let (replaced, replaced_names) = ((field.text(), field.selection()), names(&field));
        field.press("ctrl-z");
        let undone = (field.text(), field.selection(), names(&field));
        field.press("ctrl-y");

        // Assert
        let expected_names: Vec<SharedString> = iter::once("Set Commit Message".into()).chain(typed.iter().cloned()).collect();
        assert_eq!((&replaced, replaced_names), (&("from a command".to_owned(), 14..14), expected_names), "several lines: {has_lines}");
        assert_eq!(undone, ("typed".to_owned(), 4..5, typed), "several lines: {has_lines}");
        assert_eq!((field.text(), field.selection()), replaced, "several lines: {has_lines}");
    }
}

/// Covers the text that a command puts into a field, among the edge cases of specs/shell/text-field.md: the owner is told once, as of typed text, and not at
/// all when the text stays as it was.
#[test]
fn replace_text_when_a_command_calls_it_should_tell_the_owner_of_the_change() {
    for has_lines in [true, false] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "before");

        // Act
        let told = ["after", "after"].map(|text| {
            field.update(|shown, context| shown.replace_text(text, "Set Commit Message", context));
            field.events.borrow_mut().split_off(0)
        });

        // Assert
        assert_eq!(told, [vec![TextFieldEvent::Changed], vec![]], "several lines: {has_lines}");
    }
}

/// Covers TEXTFIELD-010 and TEXTFIELD-020: a text that a command puts into a field has the line breaks that the field allows.
#[test]
fn replace_text_when_the_text_has_line_breaks_should_keep_them_only_in_a_field_with_several_lines() {
    for (has_lines, expected) in [(true, "one\ntwo"), (false, "one two")] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "");

        // Act
        field.update(|shown, context| shown.replace_text("one\ntwo", "Set Commit Message", context));

        // Assert
        assert_eq!(field.text(), expected);
    }
}

/// Covers the disabled field among the edge cases of specs/shell/text-field.md: the user can neither select nor change its text, with the mouse, the keys or a
/// command of the Edit menu, not even when it had the focus before.
#[test]
fn set_enabled_when_the_field_is_disabled_should_keep_the_user_from_its_text() {
    let actions: [(&str, Action); 10] = [
        ("typing", |field| field.window.simulate_input("x")),
        ("Enter and Backspace", |field| field.press("enter backspace")),
        ("pasting", |field| field.press("ctrl-v")),
        ("undoing", |field| field.press("ctrl-z")),
        ("selecting with the keys", |field| field.press("shift-left ctrl-a")),
        ("a double click", FieldWindow::double_click),
        ("Select All", |field| field.update(TextField::select_all)),
        ("Paste", |field| field.update(TextField::paste_clipboard)),
        ("Delete", |field| field.update(TextField::delete_forward)),
        ("Undo", |field| field.update(|shown, context| shown.take_steps(UndoDirection::Undo, 1, context))),
    ];

    for has_lines in [true, false] {
        for (action, act) in actions {
            // Arrange
            let mut field = FieldWindow::with(has_lines, "one");
            field.window.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
            field.window.simulate_input(" two");
            field.press("left");
            field.update(|shown, context| shown.set_enabled(false, context));
            let is_enabled = field.field.read_with(&field.window, |shown, _| shown.is_enabled());

            // Act
            act(&mut field);

            // Assert
            field.window.run_until_parked();
            assert!(!is_enabled);
            assert_eq!((field.text(), field.selection().is_empty()), ("one two".to_owned(), true), "{action}, several lines: {has_lines}");
        }
    }
}

/// Covers the disabled field among the edge cases of specs/shell/text-field.md: its owner can show another text in it, and once it is enabled again the user
/// can go on typing. A new field is enabled.
#[test]
fn set_enabled_when_the_field_is_enabled_again_should_let_the_user_type() {
    for has_lines in [true, false] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "one");
        let is_enabled_at_first = field.field.read_with(&field.window, |shown, _| shown.is_enabled());

        // Act
        field.update(|shown, context| {
            shown.set_enabled(false, context);
            shown.set_text("another", context);
        });
        let while_disabled = field.text();
        field.update(|shown, context| shown.set_enabled(true, context));
        field.window.simulate_input("!");

        // Assert
        assert!(is_enabled_at_first);
        assert_eq!((&*while_disabled, &*field.text()), ("another", "another!"), "several lines: {has_lines}");
    }
}

/// Covers the disabled field among the edge cases of specs/shell/text-field.md: a click does not give it the focus, so that the keys stay where they were.
#[test]
fn click_when_the_field_is_disabled_should_not_give_it_the_focus() {
    for has_lines in [true, false] {
        // Arrange
        let mut field = FieldWindow::with(has_lines, "text");
        field.window.update(Window::blur);
        field.update(|shown, context| shown.set_enabled(false, context));

        // Act
        field.click(point(px(10.0), px(HEIGHT / 2.0)), Modifiers::none());

        // Assert
        let shown = field.field.clone();
        assert!(!field.window.update(|window, app| shown.focus_handle(app).is_focused(window)), "several lines: {has_lines}");
        assert!(field.selection().is_empty(), "several lines: {has_lines}");
    }
}

/// Covers VARIABLES-137: what a person types goes to the owner that asked for it, which puts it in, and every other change goes into the field itself. A
/// disabled field hands nothing over.
#[test]
fn typing_through_when_a_person_types_should_give_the_text_to_the_owner() {
    // Arrange
    let mut field = FieldWindow::with_one_line("one");
    let taken: Rc<RefCell<Vec<String>>> = Rc::default();
    let owner_taken = Rc::clone(&taken);
    field.update(move |shown, context| {
        let made = TextField::new("one", STYLE, context).typing_through(move |typed, _| owner_taken.borrow_mut().push(typed.to_owned()));
        *shown = made;
    });
    field.window.update(|window, app| window.focus(&field.field.focus_handle(app), app));
    field.window.run_until_parked();

    // Act
    field.window.simulate_input("aé");
    let after_typing = field.text();
    field.update(|shown, context| shown.type_text("!", context));
    field.press("backspace backspace");
    let after_keys = field.text();
    field.update(|shown, context| shown.set_enabled(false, context));
    field.window.simulate_input("z");

    // Assert
    assert_eq!(*taken.borrow(), ["a", "é"]);
    assert_eq!((&*after_typing, &*after_keys), ("one", "on"));
}

/// Covers VARIABLES-137: a part that the owner replaces is one step with the caret behind it, and a range that is no place in the text does no harm.
#[test]
fn replace_range_when_the_owner_replaces_a_part_should_be_one_step() {
    // Arrange
    let mut field = FieldWindow::with_one_line("1 + dé");

    // Act
    field.update(|shown, context| shown.replace_range(4..7, "depth", "Completion", context));
    let replaced = (field.text(), field.selection());
    field.press("ctrl-z");

    // Assert
    assert_eq!(replaced, ("1 + depth".to_owned(), 9..9));
    assert_eq!(field.text(), "1 + dé");
}

/// Covers VARIABLES-137 with COMPLETION-012: only Backspace and Delete count as deleting, until the next change.
#[test]
fn was_shortened_when_the_text_changes_should_tell_only_of_the_keys_that_delete() {
    // Arrange
    let cases = [("backspace", true), ("delete", true), ("ctrl-backspace", true), ("backspace ctrl-z", false), ("shift-left ctrl-x", false), ("right", false)];
    for (keys, expected) in cases {
        let mut field = FieldWindow::with_one_line("one two");
        field.go_to(5);

        // Act
        field.press(keys);

        // Assert
        assert_eq!(field.field.read_with(&field.window, |shown, _| shown.was_shortened()), expected, "{keys}");
    }
}

/// Covers VARIABLES-137: a place of the text is where the caret is drawn there, and at the side of the field while the text there is scrolled away.
#[test]
fn place_of_when_the_text_is_scrolled_should_stay_inside_the_field() {
    // Arrange
    let mut field = FieldWindow::with_one_line(&"wide ".repeat(40));
    field.press("end");
    let caret = field.caret();
    let shown = field.field.clone();

    // Act
    let [start, end] = field.window.update(|window, app| [0, 200].map(|offset| shown.read(app).place_of(offset, window).unwrap_or_default()));

    // Assert
    assert!(start.size.height > px(0.0) && end.size.height > px(0.0), "the field was drawn");
    assert_eq!(start.left(), px(0.0));
    assert!((end.left() - caret.left()).abs() <= px(1.0) && end.left() <= px(WIDTH), "{end:?} {caret:?}");
}
