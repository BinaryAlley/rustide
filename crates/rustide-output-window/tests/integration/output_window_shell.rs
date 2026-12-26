//! [`OutputWindowShell`]: the shell with the Output window and the text editor, for the tests of the window (specs/build/output-window.md).
//!
//! What the specs leave open and the tests need is assumed here, and nowhere else:
//!
//! - The state `output.text` has these fields besides those it had before the window: `isFollowing`, `isWrapping`, `firstVisibleLine`, `caret` with `line` and
//!   `character`, `openedLine`, `toolbar`, `contextMenu` and `isContextMenuOpen`; and each of its lines has `kind` and `kindSource`. Lines and characters are
//!   counted from 0, as `output.go-to-message` and `lines` count them.
//! - Parts of the window have the debug selectors [`TOOLBAR`], [`SOURCE_BOX`], [`TEXT_AREA`], [`SCROLL_BAR`] and [`SCROLL_THUMB`]. Each line that is laid out
//!   has `output-line-N` around its full row and `output-line-text-N` around exactly the text that is laid out.
//! - The text of a line that is laid out is what `rustide_user_interface::shown_text` returns for the line and the visible columns, as no test can read what is
//!   painted.

use std::{
    fs, iter,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{
    AppContext as _, Bounds, ClipboardItem, Entity, Hsla, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, TouchPhase, VisualTestContext, point, px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_output_window::OutputWindow;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, MainWindow, OutputService, SolutionService, StatePart, StateRegistry, StatusMessage,
    install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states, to_color,
};
use rustide_workspace::{FilePlace, HostLaunchOptions, OutputEntry, OutputMessage, OutputText, Severity, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The toolbar (OUTPUT-001).
pub(crate) const TOOLBAR: &str = "output-toolbar";

/// The drop-down box with the outputs (OUTPUT-002).
pub(crate) const SOURCE_BOX: &str = "output-source-box";

/// The area of the text, without the scroll bars (OUTPUT-001).
pub(crate) const TEXT_AREA: &str = "output-text";

/// The vertical scroll bar beside the text (OUTPUT-004).
pub(crate) const SCROLL_BAR: &str = "output-vertical-scroll-bar";

/// The thumb in the scroll bar.
pub(crate) const SCROLL_THUMB: &str = "output-vertical-scroll-thumb";

/// How many lines around the first visible one are looked at to find those that are laid out. No window of the tests shows as many.
const NEARBY_LINES: usize = 400;

/// A place in the text: its line and the character before which it is, both counted from 0.
pub(crate) type TextPlace = (usize, usize);

/// The shell with the Output window docked in it, the text editor, and the main window, in which the Output window has the focus.
pub(crate) struct OutputWindowShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// The Output window.
    pub(crate) view: Entity<OutputWindow>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The folder of the files that messages name; removed when the shell is dropped.
    folder: TempDir,
}

impl OutputWindowShell {
    /// Sets up the shell with no output, and gives the Output window the focus.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::after_preparing(|_, _| Ok(()))
    }

    /// Sets up the shell as [`Self::new`] does, but lets `prepare` do something with the Output window before the main window opens, when nothing was drawn
    /// yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up, or the error of `prepare`.
    pub(crate) fn after_preparing(prepare: impl FnOnce(&TestAppContext, &Entity<OutputWindow>) -> Result<(), String>) -> Result<Self, String> {
        let mut context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking, view) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.3));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            let view = OutputWindow::create(app).map_err(|error| error.to_string())?;
            OutputWindow::register_tool_window(&view, &docking, app).map_err(|error| error.to_string())?;
            install_key_bindings(app);
            Ok::<_, String>((solution, documents, docking, view))
        })?;
        prepare(&context, &view)?;
        let window_solution = solution.clone();
        let (_main_window, window) =
            context.add_window_view(move |window, window_context| MainWindow::new(window_solution, docking, documents, window, window_context));
        let mut window = window.clone();
        window.update(|opened, _| opened.activate_window());
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let mut shell = Self { context, window, view, solution, folder };
        shell.show();
        Ok(shell)
    }

    /// Sets up the shell with the output "Build" holding `lines`, and returns both.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_lines(lines: impl IntoIterator<Item = OutputEntry>) -> Result<(Self, OutputText), String> {
        let shell = Self::new()?;
        let output = shell.register("Build")?;
        output.append(lines);
        shell.settle();
        Ok((shell, output))
    }

    /// Registers the output `name`.
    ///
    /// # Errors
    ///
    /// Returns the name when it is taken.
    pub(crate) fn register(&self, name: &'static str) -> Result<OutputText, String> {
        self.context.update(|app| OutputService::register(app, name)).map_err(str::to_owned)
    }

    /// Shows the Output window and gives it the focus, as View > Output does.
    pub(crate) fn show(&mut self) {
        self.run("view.output", &[]);
        self.window.run_until_parked();
    }

    /// Lets everything that waits for a moment happen, such as taking over what was written.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Opens a solution and closes it again.
    pub(crate) fn open_and_close_a_solution(&self) {
        let load = SampleSolutionLoad::new();
        self.context.update(|app| self.solution.update(app, |service, context| service.open_load(load.load(), context)));
        self.context.run_until_parked();
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.settle();
    }

    /// Returns the value of the state `id`, or null when it is not registered.
    pub(crate) fn state(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the field `name` of the state `output.text`.
    pub(crate) fn field(&self, name: &str) -> Value {
        self.state("output.text").get(name).cloned().unwrap_or_default()
    }

    /// Returns the field `name` of the state `output.text` as a number.
    pub(crate) fn number(&self, name: &str) -> Option<usize> {
        self.field(name).as_u64().and_then(|value| usize::try_from(value).ok())
    }

    /// Returns where the caret is, as the state says.
    pub(crate) fn caret(&self) -> Option<TextPlace> {
        let caret = self.field("caret");
        let part = |name: &str| caret.get(name).and_then(Value::as_u64).and_then(|value| usize::try_from(value).ok());
        Some((part("line")?, part("character")?))
    }

    /// Returns the text of the line `index` as the state shows it.
    pub(crate) fn line_text(&self, index: usize) -> Option<String> {
        let part = StatePart::new(Some(index), Some(1));
        let state = self.context.read(|app| StateRegistry::read_part(app, "output.text", part))?;
        state.pointer("/lines/0/text")?.as_str().map(str::to_owned)
    }

    /// Returns the entry of the toolbar that runs `command`, as the state shows it.
    pub(crate) fn toolbar_entry(&self, command: &str) -> Value {
        entry_of(&self.field("toolbar"), command)
    }

    /// Returns the lines that are laid out, in order. Those far from the visible ones are not looked at.
    pub(crate) fn drawn_lines(&mut self) -> Vec<usize> {
        let first = self.number("firstVisibleLine").unwrap_or_default().saturating_sub(NEARBY_LINES);
        (first..first + 2 * NEARBY_LINES).filter(|index| self.row(*index).is_some()).collect()
    }

    /// Returns the lines whose rows are wholly inside the text area, in order.
    pub(crate) fn wholly_visible_lines(&mut self) -> Vec<usize> {
        let area = self.bounds(TEXT_AREA);
        let is_inside = |row: Bounds<Pixels>| row.top() >= area.top() - px(0.5) && row.bottom() <= area.bottom() + px(0.5);
        self.drawn_lines().into_iter().filter(|index| self.row(*index).is_some_and(is_inside)).collect()
    }

    /// Returns where the row of the line `index` is drawn, or `None` when it is not laid out.
    pub(crate) fn row(&mut self, index: usize) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(selector(&format!("output-line-{index}")))
    }

    /// Returns where the text of the line `index` is drawn, or `None` when it is not laid out.
    pub(crate) fn text_bounds(&mut self, index: usize) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(selector(&format!("output-line-text-{index}")))
    }

    /// Returns where the element with the debug selector `name` is drawn.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
    pub(crate) fn bounds(&mut self, name: &'static str) -> Bounds<Pixels> {
        self.window.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn"))
    }

    /// Returns the width of one character, worked out from the first visible line, which therefore has to be a short one of plain letters.
    fn character_width(&mut self) -> Pixels {
        let first = self.drawn_lines().into_iter().find(|index| self.line_text(*index).is_some_and(|text| is_plain(&text)));
        let width = first.and_then(|index| Some((self.text_bounds(index)?.size.width, self.line_text(index)?.len())));
        width.map_or(px(0.0), |(width, length)| width * (1.0 / f32::from(u16::try_from(length).unwrap_or(u16::MAX))))
    }

    /// Returns a point in the window just right of the start of the column `column` of the line `index`, so that a click there puts the caret before it.
    ///
    /// # Panics
    ///
    /// Panics when the line is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "a line that is not drawn must fail the test that points at it")]
    pub(crate) fn point_in(&mut self, (index, column): TextPlace) -> Point<Pixels> {
        let character_width = self.character_width();
        let (Some(row), Some(text)) = (self.row(index), self.text_bounds(index)) else { panic!("line {index} is not drawn") };
        point(text.left() + character_width * (f32::from(u16::try_from(column).unwrap_or(u16::MAX)) + 0.25), row.center().y)
    }

    /// Clicks before the column `column` of the line `index`, with `modifiers` held.
    pub(crate) fn click_text(&mut self, place: TextPlace, modifiers: Modifiers) {
        let position = self.point_in(place);
        self.window.simulate_click(position, modifiers);
        self.window.run_until_parked();
    }

    /// Double-clicks the column `column` of the line `index`, as the system reports it: a click, and then one that is the second.
    pub(crate) fn double_click_text(&mut self, place: TextPlace) {
        let position = self.point_in(place);
        for click_count in [1, 2] {
            let (button, modifiers) = (MouseButton::Left, Modifiers::none());
            self.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
            self.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
        }
        self.window.run_until_parked();
    }

    /// Clicks the column `column` of the line `index` with the right button.
    pub(crate) fn right_click_text(&mut self, place: TextPlace) {
        let position = self.point_in(place);
        self.window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
        self.window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Selects from `start` to `end` by dragging.
    pub(crate) fn drag(&mut self, start: TextPlace, end: TextPlace) {
        let (from, to) = (self.point_in(start), self.point_in(end));
        self.window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        self.window.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        self.window.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Clicks the middle of the element with the debug selector `name`.
    pub(crate) fn click(&mut self, name: &'static str) {
        let position = self.bounds(name).center();
        self.window.simulate_click(position, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Turns the wheel over the text by `lines` lines, up when positive.
    pub(crate) fn turn_wheel(&mut self, lines: f32) {
        let position = self.bounds(TEXT_AREA).center();
        self.window.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0.0, lines)),
            modifiers: Modifiers::none(),
            touch_phase: TouchPhase::Moved,
            ..ScrollEvent::default()
        });
        self.window.run_until_parked();
    }

    /// Presses `keys`.
    pub(crate) fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Empties the clipboard, presses Ctrl+C in the Output window, and returns what is on the clipboard then, with LF for every line break.
    pub(crate) fn copy(&mut self) -> String {
        self.context.write_to_clipboard(ClipboardItem::new_string("nothing was copied".to_owned()));
        self.press("ctrl-c");
        self.clipboard()
    }

    /// Returns the text on the clipboard, with LF for every line break.
    pub(crate) fn clipboard(&self) -> String {
        self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default().replace("\r\n", "\n")
    }

    /// Returns the color that a token of the active theme has on the screen.
    pub(crate) fn color(&self, token: impl FnOnce(&Theme) -> ThemeColor) -> Hsla {
        self.context.read(|app| to_color(token(&ActiveTheme::of(app))))
    }

    /// Returns the color of the box painted last at `position`, or `None` when none is.
    pub(crate) fn color_at(&mut self, position: Point<Pixels>) -> Option<Hsla> {
        let (quads, scale_factor) = self.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let scaled = position.scale(scale_factor);
        let shown = quads.iter().filter(|quad| quad.bounds.contains(&scaled) && quad.content_mask.bounds.contains(&scaled));
        shown.filter_map(|quad| quad.background.as_solid()).rfind(|color| color.a > 0.0)
    }

    /// Returns whether a caret is painted in the text area.
    pub(crate) fn is_caret_painted(&mut self) -> bool {
        let caret = self.color(|theme| theme.colors.caret);
        let area = self.bounds(TEXT_AREA);
        let (quads, scale_factor) = self.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        quads.iter().any(|quad| quad.background.as_solid() == Some(caret) && area.scale(scale_factor).contains(&quad.bounds.center()))
    }

    /// Writes `text` to the file `name` and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn write_file(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.folder.path().join(name);
        fs::write(&path, text).map_err(|error| error.to_string())?;
        Ok(path)
    }

    /// Returns the state of the active document's editor.
    pub(crate) fn editor(&self) -> Value {
        let documents = self.state("shell.documents");
        let active = documents.get("active").cloned().unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.get("state")).cloned().unwrap_or_default()
    }

    /// Waits until the active document has been read from the disk.
    pub(crate) fn wait_for_document(&self) {
        self.context.executor().allow_parking();
        self.settle();
    }
}

/// Returns `name` as a debug selector.
fn selector(name: &str) -> &'static str {
    Box::leak(name.to_owned().into_boxed_str())
}

/// Returns whether `text` is short and has only characters that are one column wide.
fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.len() < 100 && text.chars().all(|character| character.is_ascii() && !character.is_ascii_control())
}

/// Returns the entry of `entries`, a list of toolbar controls or menu rows, that runs `command`.
pub(crate) fn entry_of(entries: &Value, command: &str) -> Value {
    entries.as_array().and_then(|all| all.iter().find(|entry| entry.get("command") == Some(&json!(command)))).cloned().unwrap_or_default()
}

/// Returns the entry that a tool's plain `text` is written as.
pub(crate) fn plain(text: &str) -> OutputEntry {
    OutputEntry { text: text.to_owned(), project_number: None, message: None }
}

/// Returns `count` plain entries, "line 0" and so on.
pub(crate) fn numbered(count: usize) -> impl Iterator<Item = OutputEntry> {
    iter::successors(Some(0_usize), |index| index.checked_add(1)).take(count).map(|index| plain(&format!("line {index}")))
}

/// Returns the entry of a message that says `text` with `severity`, and names the line `line` and the column `column` of the file at `path`.
pub(crate) fn message(text: &str, severity: Severity, path: &Path, line: u32, column: Option<u32>) -> OutputEntry {
    let place = FilePlace { path: path.to_path_buf(), line, column };
    OutputEntry { text: text.to_owned(), project_number: None, message: Some(OutputMessage { severity, place: Some(place) }) }
}
