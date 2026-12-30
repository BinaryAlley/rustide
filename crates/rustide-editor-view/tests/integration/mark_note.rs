//! Integration tests for the note that a feature puts behind the line of its mark, and for the window that points at it
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-060 and DEBUGRUN-061). Sizes and places are only compared with each other.

use std::{cell::Cell, rc::Rc, slice};

use gpui::{
    AnyView, AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, Modifiers, Pixels, Render, SharedString, Styled as _, Window, div, px,
};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{CommandDispatcher, MarkNote, MarkWords, NoteWindow, TextSurfaceHandle, install_key_bindings};

use crate::text_surface_shell::{LOWER, SurfaceShell, WITH_ICON, line_range, lower_fill, numbered_lines, offsets};

/// The command that a click on the icon runs.
const PRESS: CommandId = CommandId::new("test.press-note");

/// The command of the key that closes the window.
const CLOSE: CommandId = CommandId::new("test.close-note");

/// The key context of the text while the window is open.
const KEY_CONTEXT: &str = "TestNote";

/// The debug selector of [`StandInWindow`].
const WINDOW: &str = "stand-in-window";

/// A window of a feature.
struct StandInWindow;

impl Render for StandInWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(300.0)).h(px(120.0)).debug_selector(|| WINDOW.to_owned())
    }
}

/// The shell with a text of 200 lines and the commands of a note, which count how often they ran.
struct NoteShell {
    /// The shell.
    shell: SurfaceShell,
    /// The text.
    text: String,
    /// How often the icon was pressed.
    presses: Rc<Cell<u32>>,
    /// How often the window was closed with the key.
    closings: Rc<Cell<u32>>,
}

impl NoteShell {
    /// Opens the text.
    ///
    /// # Errors
    ///
    /// Returns why the document or the commands could not be set up.
    fn new() -> Result<Self, String> {
        let text = numbered_lines(200);
        let shell = SurfaceShell::new("Statement.txt", &text)?;
        let (presses, closings) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let commands = [
            (Command::new(PRESS, "Press Note"), Rc::clone(&presses)),
            (Command::new(CLOSE, "Close Note").with_shortcut("Esc").with_shortcut_context(KEY_CONTEXT), Rc::clone(&closings)),
        ];
        for (command, count) in commands {
            let handler = Rc::new(move |_: &_, _: &mut _| {
                count.set(count.get() + 1);
                Ok(())
            });
            shell.fixture.context.update(|app| CommandDispatcher::register(app, command, Some(handler))).map_err(|error| error.to_string())?;
        }
        shell.fixture.context.update(install_key_bindings);
        Ok(Self { shell, text, presses, closings })
    }

    /// Marks the line `line` and gives the mark a note, with a window when `is_pinned` says how it stands.
    fn note(&mut self, line: usize, is_pinned: Option<bool>) {
        self.shell.mark(&WITH_ICON, slice::from_ref(&line_range(&self.text, line)));
        self.shell.update(|surface, app| {
            let popup = is_pinned.map(|pinned| NoteWindow { view: AnyView::from(app.new(|_| StandInWindow)), is_pinned: pinned, key_context: KEY_CONTEXT });
            surface.set_mark_note(&WITH_ICON, Some(MarkNote { icon: "error", tooltip: SharedString::from("thrown here"), command: PRESS, popup }), app);
        });
    }

    /// Returns where the element with the debug selector `selector` is, if it is drawn.
    fn bounds(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        self.shell.window.debug_bounds(selector)
    }
}

/// Covers DEBUGRUN-060: the icon stands behind the end of the line in which the mark ends, before the words behind that line, moves with the text, and a click
/// on it runs the command and leaves the caret where it is. It goes with the mark.
#[test]
fn set_mark_note_when_a_mark_is_in_view_should_draw_the_icon_behind_its_line_and_run_the_command_on_a_click() {
    // Arrange
    let mut noted = NoteShell::new().expect("the document opens");
    noted.note(3, None);
    let words = MarkWords { after_line: Some("late".into()), icon_tooltip: None, bar_tooltip: None };
    noted.shell.update(|surface, app| surface.set_mark_words(&WITH_ICON, Some(words), app));
    let place = line_range(&noted.text, 3);
    noted.shell.mark(&LOWER, slice::from_ref(&place));
    let scale = noted.shell.window.update(|window, _| window.scale_factor());
    let line = noted.shell.painted(lower_fill).first().map(|quad| quad.bounds).expect("the line is painted");
    let caret = noted.shell.read(TextSurfaceHandle::selected_range);

    // Act
    let icon = noted.bounds("editor-mark-note").expect("the icon is drawn");
    let after_line = noted.bounds("editor-line-note-3").expect("the words are drawn");
    noted.shell.window.simulate_click(icon.center(), Modifiers::none());
    noted.shell.draw();
    let caret_after = noted.shell.read(TextSurfaceHandle::selected_range);
    noted.shell.run("editor.set-selection", &[("anchor", &place.end.to_string())]);
    noted.shell.run("editor.insert-text", &[("text", " and more")]);
    let moved = noted.bounds("editor-mark-note").expect("the icon is drawn");
    noted.shell.update(|surface, app| surface.set_marks(&WITH_ICON, None, app));
    let is_left_behind = noted.bounds("editor-mark-note").is_some();

    // Assert
    let drawn = icon.scale(scale);
    assert!(drawn.left() > line.right() && drawn.top() >= line.top() && drawn.bottom() <= line.bottom(), "{drawn:?}, {line:?}");
    assert!(after_line.left() >= icon.right(), "{icon:?}, {after_line:?}");
    assert_eq!((noted.presses.get(), caret_after), (1, caret));
    assert!(moved.left() > icon.left() && moved.top() == icon.top(), "{icon:?}, {moved:?}");
    assert!(!is_left_behind);
}

/// Covers DEBUGRUN-061: the window stands below the line, or above it when there is no room below, always inside of the main window, and a tip leads from it to
/// the icon. Without a window in the note none is drawn.
#[test]
fn set_mark_note_when_the_window_is_open_should_place_it_below_the_line_or_above_without_room() {
    // Arrange
    let mut noted = NoteShell::new().expect("the document opens");
    let (_, last) = noted.shell.lines_in_view();
    let last_whole = usize::try_from(last).unwrap_or(1).saturating_sub(1);

    for (line, is_below) in [(3, true), (last_whole, false)] {
        // Act
        noted.note(line, None);
        let without = noted.bounds(WINDOW).is_some();
        noted.note(line, Some(false));
        let icon = noted.bounds("editor-mark-note").expect("the icon is drawn");
        let window = noted.bounds(WINDOW).expect("the window is drawn");
        let tip = noted.bounds("editor-mark-note-tip").expect("the tip is drawn");
        let whole = noted.shell.window.update(|drawn, _| drawn.viewport_size());

        // Assert
        assert!(!without, "line {line}");
        assert_eq!((window.top() >= icon.bottom(), window.bottom() <= icon.top()), (is_below, !is_below), "line {line}: {icon:?}, {window:?}");
        assert!(window.left() < icon.left() && window.right() > icon.right(), "line {line}: {icon:?}, {window:?}");
        assert!(window.top() >= px(0.0) && window.bottom() <= whole.height, "line {line}: {window:?}");
        let (between, tip_middle) = (if is_below { (icon.bottom(), window.top()) } else { (window.bottom(), icon.top()) }, tip.center().y);
        assert!(between.0 <= tip_middle && tip_middle <= between.1, "line {line}: {tip:?}, {icon:?}, {window:?}");
    }
}

/// Covers DEBUGRUN-061: scrolled out of view, the line takes the window with it, and brings it back; a pinned one stays in view.
#[test]
fn set_mark_note_when_the_line_is_scrolled_away_should_keep_only_a_pinned_window_in_view() {
    for is_pinned in [false, true] {
        // Arrange
        let mut noted = NoteShell::new().expect("the document opens");
        noted.note(100, Some(is_pinned));
        let mut look_from = |line: usize| {
            let start = line_range(&noted.text, line).start;
            noted.shell.update(|surface, app| surface.show_range(offsets(start..start), app));
            let area = noted.shell.window.debug_bounds("editor-text-area").expect("the text is drawn");
            noted.shell.window.debug_bounds(WINDOW).map(|window| window.intersects(&area))
        };

        // Act
        let shown = [100, 1, 200, 100].map(&mut look_from);

        // Assert
        let away = is_pinned.then_some(true);
        assert_eq!(shown, [Some(true), away, away, Some(true)], "pinned: {is_pinned}");
    }
}

/// Covers DEBUGRUN-061: with the focus in the text, the key of the window closes it, and it does nothing more once the note has no window.
#[test]
fn set_mark_note_when_the_window_is_open_should_give_the_text_its_key_context() {
    // Arrange
    let mut noted = NoteShell::new().expect("the document opens");
    noted.note(3, Some(false));

    // Act
    noted.shell.window.simulate_keystrokes("escape");
    let with_window = noted.closings.get();
    noted.note(3, None);
    noted.shell.window.simulate_keystrokes("escape");

    // Assert
    assert_eq!((with_window, noted.closings.get()), (1, 1));
}

/// Covers DEBUGRUN-061: what else is open in the text takes the key first, here a box over the corner.
#[test]
fn set_mark_note_when_a_box_is_over_the_corner_should_leave_the_key_to_it() {
    // Arrange
    let mut noted = NoteShell::new().expect("the document opens");
    noted.note(3, Some(false));
    noted.shell.put_box();

    // Act
    noted.shell.window.simulate_keystrokes("escape");

    // Assert
    assert_eq!(noted.closings.get(), 0);
}
