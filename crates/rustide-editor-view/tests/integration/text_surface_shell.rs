//! [`SurfaceShell`]: the text editor with the main window and an open document, and what a feature puts on its [`TextSurfaceHandle`]: kinds of marks and a box.

use std::{cmp::Ordering, ops::Range, slice, sync::Arc};

use gpui::{
    AnyView, App, AppContext as _, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Pixels, Point, Quad, Render, Styled as _,
    VisualTestContext, Window, div, point, px, size,
};
use rustide_editor::TextMarks;
use rustide_text::ByteOffset;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{
    CornerBox, DockingService, LineBar, MainWindow, SolutionService, TextMarkKind, TextSurfaceHandle, install_key_bindings, to_color,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;

use crate::editor_fixture::EditorFixture;

/// The debug selector of [`StandInBox`].
pub(crate) const BOX: &str = "stand-in-box";

/// The word that the key context of the text has while [`StandInBox`] is over it.
pub(crate) const BOX_CONTEXT: &str = "StandInBox";

/// Marks that lie under those of [`UPPER`]. All kinds have colors that nothing else is drawn in, so that the tests find them.
pub(crate) static LOWER: TextMarkKind = TextMarkKind {
    id: "test.lower",
    order: 11,
    fill: lower_fill,
    border: None,
    scroll_bar: Some(lower_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// Marks that lie over those of [`LOWER`].
pub(crate) static UPPER: TextMarkKind = TextMarkKind {
    id: "test.upper",
    order: 12,
    fill: upper_fill,
    border: None,
    scroll_bar: Some(upper_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// Marks that have none in the scroll bar.
pub(crate) static TEXT_ONLY: TextMarkKind =
    TextMarkKind { id: "test.text-only", order: 13, fill: upper_fill, border: None, scroll_bar: None, text: None, margin_icon: None, line_bar: None };

/// Marks that have an icon in the margin beside the line in which they begin.
pub(crate) static WITH_ICON: TextMarkKind = TextMarkKind {
    id: "test.with-icon",
    order: 14,
    fill: upper_fill,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: Some("show-next-statement"),
    line_bar: None,
};

/// Marks that have a bar beside their lines, in the margin and in the scroll bar.
pub(crate) static WITH_BAR: TextMarkKind = TextMarkKind {
    id: "test.with-bar",
    order: 15,
    fill: upper_fill,
    border: None,
    scroll_bar: None,
    text: None,
    margin_icon: None,
    line_bar: Some(LineBar { margin: Some(lower_fill), scroll_bar: Some(lower_scroll_bar) }),
};

/// What gives a kind of marks one of its colors.
pub(crate) type ColorOf = fn(&ThemeColors) -> ThemeColor;

/// Returns the color of [`LOWER`] behind the text.
pub(crate) fn lower_fill(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x11, 0x22, 0x33)
}

/// Returns the color of [`LOWER`] in the scroll bar.
pub(crate) fn lower_scroll_bar(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x22, 0x33, 0x44)
}

/// Returns the color of [`UPPER`] and [`TEXT_ONLY`] behind the text.
pub(crate) fn upper_fill(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x33, 0x44, 0x55)
}

/// Returns the color of [`UPPER`] in the scroll bar.
pub(crate) fn upper_scroll_bar(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x44, 0x55, 0x66)
}

/// A box that a feature puts over the text.
pub(crate) struct StandInBox {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl StandInBox {
    /// Creates the box.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        Self { focus_handle: context.focus_handle() }
    }
}

impl Focusable for StandInBox {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for StandInBox {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(300.0)).h(px(70.0)).track_focus(&self.focus_handle).debug_selector(|| BOX.to_owned())
    }
}

/// The text editor with the main window, which has the shortcuts, and one document in it.
pub(crate) struct SurfaceShell {
    /// The editor.
    pub(crate) fixture: EditorFixture,
    /// The window.
    pub(crate) window: VisualTestContext,
    /// The document's text as features reach it.
    pub(crate) surface: TextSurfaceHandle,
}

impl SurfaceShell {
    /// Opens the file `name` with `text` in the main window, which then has the focus in the text.
    ///
    /// # Errors
    ///
    /// Returns why the document could not be opened, or that it shows no text.
    pub(crate) fn new(name: &str, text: &str) -> Result<Self, String> {
        let mut fixture = EditorFixture::new()?;
        let documents = fixture.documents.clone();
        let (solution, docking) = fixture.context.update(|app| {
            install_key_bindings(app);
            (app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())), app.new(|_| DockingService::new(0.25)))
        });
        let (_, opened) = fixture.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        fixture.open(name, text)?;
        let surface = surface_of(&fixture)?;
        let mut shell = Self { fixture, window, surface };
        shell.draw();
        Ok(shell)
    }

    /// Does `work` with the surface, and draws what came of it.
    pub(crate) fn update<T>(&mut self, work: impl FnOnce(&TextSurfaceHandle, &mut App) -> T) -> T {
        let surface = self.surface.clone();
        let result = self.fixture.context.update(|app| work(&surface, app));
        self.draw();
        result
    }

    /// Reads something of the surface.
    pub(crate) fn read<T>(&self, work: impl FnOnce(&TextSurfaceHandle, &App) -> T) -> T {
        self.fixture.context.read(|app| work(&self.surface, app))
    }

    /// Lets everything that waits happen, and draws.
    pub(crate) fn draw(&mut self) {
        self.window.run_until_parked();
        self.window.update(|drawn, _| drawn.refresh());
        self.window.run_until_parked();
    }

    /// Runs the command `id` and draws what came of it.
    pub(crate) fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) {
        self.fixture.run(id, arguments);
        self.draw();
    }

    /// Puts marks of `kind` at `places`, which belong to the text as it is now.
    pub(crate) fn mark(&mut self, kind: &'static TextMarkKind, places: &[Range<usize>]) {
        let marks = self.marks(places);
        self.update(|surface, app| surface.set_marks(kind, Some(marks), app));
    }

    /// Returns marks at `places` for the text as it is now.
    ///
    /// # Panics
    ///
    /// Panics when `places` are no list of marks or there is no text, which makes the test fail.
    #[expect(clippy::expect_used, reason = "marks that cannot be made must fail the test that needs them")]
    pub(crate) fn marks(&self, places: &[Range<usize>]) -> TextMarks {
        let version = self.read(TextSurfaceHandle::text_snapshot).expect("the document has its text").version();
        let ranges: Vec<Range<ByteOffset>> = places.iter().cloned().map(offsets).collect();
        TextMarks::new(Arc::from(ranges), version).expect("the places are in order")
    }

    /// Puts a box over the text and returns its focus handle.
    pub(crate) fn put_box(&mut self) -> FocusHandle {
        self.update(|surface, app| {
            let view = app.new(StandInBox::new);
            let focus_handle = view.read(app).focus_handle.clone();
            let corner_box = CornerBox { view: AnyView::from(view), focus_handle: focus_handle.clone(), key_context: BOX_CONTEXT };
            surface.set_corner_box(Some(corner_box), app);
            focus_handle
        })
    }

    /// Returns what is painted in `color`, from top to bottom and from left to right.
    pub(crate) fn painted(&mut self, color: ColorOf) -> Vec<Quad> {
        let wanted = to_color(color(&Theme::dark().colors));
        let mut quads = self.window.update(|drawn, _| drawn.painted_quads());
        quads.retain(|quad| quad.background.as_solid() == Some(wanted));
        quads.sort_by(|first, second| {
            let place = |quad: &Quad| (quad.bounds.top().as_f32(), quad.bounds.left().as_f32());
            place(first).partial_cmp(&place(second)).unwrap_or(Ordering::Equal)
        });
        quads
    }

    /// Returns the place of `color` in the order in which everything is painted, the first time that it is used; `None` when it is not.
    pub(crate) fn place_in_painting(&mut self, color: ColorOf) -> Option<usize> {
        let wanted = to_color(color(&Theme::dark().colors));
        self.window.update(|drawn, _| drawn.painted_quads()).iter().position(|quad| quad.background.as_solid() == Some(wanted))
    }

    /// Returns the first and the last line in view, counted from 1.
    pub(crate) fn lines_in_view(&self) -> (u64, u64) {
        let state = self.fixture.state();
        let number = |name: &str| state.get(name).and_then(Value::as_u64).unwrap_or_default();
        let first = number("firstVisibleLine");
        (first, first + number("visibleRowCount").saturating_sub(1))
    }

    /// Returns whether the line `line`, counted from 1, is in view.
    pub(crate) fn is_in_view(&self, line: u64) -> bool {
        let (first, last) = self.lines_in_view();
        (first..=last).contains(&line)
    }
}

/// Returns the surface of the active document of `fixture`, as the user's features get it.
///
/// # Errors
///
/// Returns why there is none.
pub(crate) fn surface_of(fixture: &EditorFixture) -> Result<TextSurfaceHandle, String> {
    fixture.context.read(|app| {
        let documents = fixture.documents.read(app);
        let entry = documents.active().ok_or("no document is open")?;
        entry.text_surface(app)?.ok_or_else(|| "the document shows no text".to_owned())
    })
}

/// Returns where the text in `range`, counted in bytes, is in the window of `shell`, in logical pixels.
///
/// # Panics
///
/// Panics when the text is not in view, which makes the test fail.
#[expect(clippy::expect_used, reason = "text that is not in view must fail the test that needs its place")]
pub(crate) fn place_of(shell: &mut SurfaceShell, range: Range<usize>) -> Point<Pixels> {
    shell.mark(&LOWER, slice::from_ref(&range));
    let painted = shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("the text is in view");
    shell.update(|surface, app| surface.set_marks(&LOWER, None, app));
    let scale = shell.window.update(|window, _| window.scale_factor());
    let center = painted.center();
    point(px(center.x.as_f32() / scale), px(center.y.as_f32() / scale))
}

/// Returns `range`, counted in bytes, as a range of offsets.
pub(crate) fn offsets(range: Range<usize>) -> Range<ByteOffset> {
    ByteOffset::new(range.start)..ByteOffset::new(range.end)
}

/// Returns a text of `count` lines, `line 1` and so on.
pub(crate) fn numbered_lines(count: usize) -> String {
    let lines: Vec<String> = (1..=count).map(|number| format!("line {number}\n")).collect();
    lines.concat()
}

/// Returns where the line `line` of `text`, counted from 1, is, without its line break.
pub(crate) fn line_range(text: &str, line: usize) -> Range<usize> {
    let start: usize = text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum();
    let length = text.lines().nth(line.saturating_sub(1)).map_or(0, str::len);
    start..start + length
}
