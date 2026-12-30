//! [`SurfaceShell`]: the Output window as features reach it through its [`TextSurfaceHandle`], with a kind of marks and a box of its own (QUICKFIND-036).

use std::{ops::Range, sync::Arc, time::Duration};

use gpui::{
    AnyView, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Pixels, Render, Styled as _,
    TestAppContext, Window, div, px,
};
use rustide_editor::TextMarks;
use rustide_output_window::OutputWindow;
use rustide_text::{ByteOffset, LineIndex, TextVersion};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{CornerBox, OutputService, TextMarkKind, TextSurfaceHandle, to_color};
use rustide_workspace::{OutputEntry, OutputText};

use crate::output_window_shell::{OutputWindowShell, numbered};

/// The debug selector of [`StandInBox`].
pub(crate) const BOX: &str = "stand-in-box";

/// Marks in colors that nothing else is drawn in, so that the tests find them.
pub(crate) static MARK: TextMarkKind = TextMarkKind {
    id: "test.mark",
    order: 11,
    fill: mark_fill,
    border: None,
    scroll_bar: Some(mark_scroll_bar),
    text: None,
    margin_icon: None,
    line_bar: None,
};

/// What gives something that is drawn its color.
pub(crate) type ColorOf = fn(&ThemeColors) -> ThemeColor;

/// Returns the color of [`MARK`] behind the text.
pub(crate) fn mark_fill(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x11, 0x22, 0x33)
}

/// Returns the color of [`MARK`] in the scroll bar.
pub(crate) fn mark_scroll_bar(_colors: &ThemeColors) -> ThemeColor {
    ThemeColor::rgb(0x22, 0x33, 0x44)
}

/// A box that a feature puts over the text.
struct StandInBox {
    /// Its focus handle.
    focus_handle: FocusHandle,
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

/// The shell with the Output window, and the text of the window as features reach it.
pub(crate) struct SurfaceShell {
    /// The shell.
    pub(crate) shell: OutputWindowShell,
    /// The text.
    pub(crate) surface: TextSurfaceHandle,
}

impl SurfaceShell {
    /// Reaches the text of the Output window in `shell`.
    pub(crate) fn new(shell: OutputWindowShell) -> Self {
        let surface = TextSurfaceHandle::new(&shell.view);
        Self { shell, surface }
    }

    /// Sets up the shell with the output "Build" holding `lines`, and returns both. The text has the focus.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_lines(lines: impl IntoIterator<Item = OutputEntry>) -> Result<(Self, OutputText), String> {
        let (shell, output) = OutputWindowShell::with_lines(lines)?;
        Ok((Self::new(shell), output))
    }

    /// Does `work` with the text, and draws what came of it.
    pub(crate) fn update<T>(&self, work: impl FnOnce(&TextSurfaceHandle, &mut App) -> T) -> T {
        let result = self.shell.context.update(|app| work(&self.surface, app));
        self.shell.settle();
        result
    }

    /// Reads something of the text.
    pub(crate) fn read<T>(&self, work: impl FnOnce(&TextSurfaceHandle, &App) -> T) -> T {
        self.shell.context.read(|app| work(&self.surface, app))
    }

    /// Returns the text that features search, or `None` while there is none.
    pub(crate) fn text(&self) -> Option<String> {
        self.read(TextSurfaceHandle::text_snapshot).map(|snapshot| snapshot.to_text())
    }

    /// Returns the version of the text that features search.
    ///
    /// # Panics
    ///
    /// Panics when there is none, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a text that is not there must fail the test that needs its version")]
    pub(crate) fn version(&self) -> TextVersion {
        self.read(TextSurfaceHandle::text_snapshot).expect("there is a text to search").version()
    }

    /// Returns where the line `index` is in the text, without its line break.
    pub(crate) fn line(&self, index: usize) -> Range<ByteOffset> {
        line_of(&self.surface, index, &self.shell.context)
    }

    /// Returns `columns` of the line `index`, which has only characters of one byte.
    pub(crate) fn part_of_line(&self, index: usize, columns: Range<usize>) -> Range<ByteOffset> {
        let start = self.line(index).start.get();
        ByteOffset::new(start + columns.start)..ByteOffset::new(start + columns.end)
    }

    /// Returns marks at `ranges` of the text at `version`.
    ///
    /// # Panics
    ///
    /// Panics when `ranges` are out of order, which makes the test fail.
    #[expect(clippy::expect_used, reason = "marks that cannot be made must fail the test that needs them")]
    pub(crate) fn marks(ranges: impl IntoIterator<Item = Range<ByteOffset>>, version: TextVersion) -> TextMarks {
        TextMarks::new(ranges.into_iter().collect::<Arc<[_]>>(), version).expect("the ranges are in order")
    }

    /// Puts marks at `ranges` of the text as it is now, in place of those before.
    pub(crate) fn mark(&self, ranges: impl IntoIterator<Item = Range<ByteOffset>>) {
        let marks = Self::marks(ranges, self.version());
        self.update(|surface, app| surface.set_marks(&MARK, Some(marks), app));
    }

    /// Returns what can be seen of everything that is painted in `color`, in the order in which it is painted.
    pub(crate) fn painted(&mut self, color: ColorOf) -> Vec<Bounds<Pixels>> {
        let wanted = to_color(color(&Theme::dark().colors));
        let (quads, scale) = self.shell.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let shown = quads.iter().filter(|quad| quad.background.as_solid() == Some(wanted));
        shown.map(|quad| quad.bounds.intersect(&quad.content_mask.bounds).map(|length| px(length.as_f32() / scale))).collect()
    }

    /// Takes the focus from everything in the window.
    pub(crate) fn blur(&mut self) {
        self.shell.window.update(Window::blur);
        self.shell.settle();
    }

    /// Returns whether `handle` has the focus.
    pub(crate) fn is_focused(&mut self, handle: &FocusHandle) -> bool {
        self.shell.window.update(|window, _| handle.is_focused(window))
    }
}

/// Returns where the line `index` is in the text of `surface`, without its line break.
///
/// # Panics
///
/// Panics when there is no such line, which makes the test fail.
#[expect(clippy::expect_used, reason = "a line that is not there must fail the test that needs its place")]
pub(crate) fn line_of(surface: &TextSurfaceHandle, index: usize, context: &TestAppContext) -> Range<ByteOffset> {
    let snapshot = context.read(|app| surface.text_snapshot(app)).expect("there is a text to search");
    let line = LineIndex::new(index);
    snapshot.line_start(line).expect("the line is there")..snapshot.line_end(line).expect("the line is there")
}

/// Lets everything that waits for a moment happen in an application whose window is not open yet.
pub(crate) fn settle(context: &TestAppContext) {
    context.run_until_parked();
    context.executor().advance_clock(Duration::from_secs(1));
    context.run_until_parked();
}

/// Writes 500 lines to the output "Build" before `view` was drawn, and puts a box there, so that features can search them. Returns the output and its text.
///
/// # Errors
///
/// Returns the name of the output when it is taken.
pub(crate) fn undrawn_output(context: &TestAppContext, view: &Entity<OutputWindow>) -> Result<(OutputText, TextSurfaceHandle), String> {
    let output = context.update(|app| OutputService::register(app, "Build")).map_err(str::to_owned)?;
    output.append(numbered(500));
    let surface = TextSurfaceHandle::new(view);
    context.update(|app| put_box(&surface, app));
    settle(context);
    Ok((output, surface))
}

/// Puts a box over the corner of `surface`, and returns its focus handle.
pub(crate) fn put_box(surface: &TextSurfaceHandle, app: &mut App) -> FocusHandle {
    let view = app.new(|context| StandInBox { focus_handle: context.focus_handle() });
    let focus_handle = view.read(app).focus_handle.clone();
    let corner_box = CornerBox { view: AnyView::from(view), focus_handle: focus_handle.clone(), key_context: "StandInBox" };
    surface.set_corner_box(Some(corner_box), app);
    focus_handle
}
