//! [`QuickFindShell`]: the shell with the text editor, Quick Find and the main window. What the spec leaves open and the tests had to settle is named here:
//!
//! - The state [`BOXES`] is a list with an entry for each open document, in no particular order, also for those whose box is not open.
//! - Find Next and the other commands that search take `text`, `matchCase`, `matchWholeWord` and `useRegularExpressions`, as those of Find in Files do.
//! - `matchCount` is null and `isCountComplete` false while the matches are counted. With more than 1,000,000 matches, `matchCount` is 1,000,000 and
//!   `isCountComplete` stays false.
//! - What a command reports that found nothing, or began again, is not settled: only the status bar, the state and the selection are looked at.

use std::{fs, ops::Range, path::Path, time::Duration};

use gpui::{App, AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_quick_find::register_quick_find;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentFolders, CommandDispatcher, DockingService, DocumentWell, FolderPlace, MainWindow, Setting, SettingsRegistry, SolutionService,
    StateRegistry, StatusMessage, install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;
use tempfile::TempDir;

/// Opens the box over the active document (QUICKFIND-001).
pub(crate) const QUICK_FIND: &str = "edit.quick-find";

/// Goes to the next match (QUICKFIND-011).
pub(crate) const FIND_NEXT: &str = "quick-find.find-next";

/// Goes to the previous match (QUICKFIND-011).
pub(crate) const FIND_PREVIOUS: &str = "quick-find.find-previous";

/// Goes to the next place with the selected text or the word at the caret (QUICKFIND-012).
pub(crate) const FIND_NEXT_SELECTED: &str = "quick-find.find-next-selected";

/// Goes to the previous place with the selected text or the word at the caret (QUICKFIND-012).
pub(crate) const FIND_PREVIOUS_SELECTED: &str = "quick-find.find-previous-selected";

/// Lists the matches of the document (QUICKFIND-017).
pub(crate) const FIND_ALL: &str = "quick-find.find-all";

/// Changes one choice of the box: its `choice` is `text` or the name of an option, and its `value` what it becomes (QUICKFIND-042).
pub(crate) const SET_CHOICE: &str = "quick-find.set-choice";

/// Closes the box (QUICKFIND-004).
pub(crate) const CLOSE: &str = "quick-find.close";

/// The state of the boxes (QUICKFIND-042).
pub(crate) const BOXES: &str = "quick-find.boxes";

/// The setting that keeps the earlier texts, which Find in Files has too (QUICKFIND-005).
const EARLIER_TEXTS: &str = "find-in-files.earlier-texts";

/// The agent that works in the shell. It was given the folder of the documents.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// How long the tests let pass for what waits for a moment, such as searching again after an edit.
const A_WHILE: Duration = Duration::from_secs(2);

/// The shell with the text editor, Quick Find and the main window.
pub(crate) struct QuickFindShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The main window, or `None` when Rustide runs without one.
    pub(crate) window: Option<VisualTestContext>,
    /// The folder of the documents' files; removed when the shell is dropped.
    folder: TempDir,
}

impl QuickFindShell {
    /// Sets up the shell with its main window open. Nothing that the user chooses is kept.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_settings(None)
    }

    /// Sets up the shell as [`Self::new`] does, with the settings file in `settings_folder`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_settings(settings_folder: Option<&Path>) -> Result<Self, String> {
        let (mut shell, solution, documents) = Self::without_window(settings_folder)?;
        let docking = shell.context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            install_key_bindings(app);
            Ok::<_, String>(docking)
        })?;
        let (_, window) = shell.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        window.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut window = window.clone();
        window.update(|opened, _| opened.activate_window());
        shell.window = Some(window);
        shell.settle();
        Ok(shell)
    }

    /// Sets up the shell without any window.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn headless() -> Result<Self, String> {
        Self::without_window(None).map(|(shell, ..)| shell)
    }

    /// Sets up the shell without any window and returns it with its solution service and the open documents.
    fn without_window(settings_folder: Option<&Path>) -> Result<(Self, Entity<SolutionService>, Entity<DocumentWell>), String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
        let (solution, documents) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            if let Some(folder) = settings_folder {
                SettingsRegistry::start(app, Some(folder.to_path_buf()));
            }
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_quick_find(app, &documents).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents))
        })?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let place = FolderPlace::new(folder.path()).follow();
        context.update(|app| AgentFolders::give(app, AGENT, vec![place]));
        let shell = Self { context, window: None, folder };
        shell.settle();
        Ok((shell, solution, documents))
    }

    /// Returns the folder of the documents' files.
    pub(crate) fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// Writes `text` to the file `name`, opens it, and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written or opened.
    pub(crate) fn open(&self, name: &str, text: &str) -> Result<String, String> {
        let path = self.folder.path().join(name);
        fs::write(&path, text).map_err(|error| error.to_string())?;
        let path = path.to_string_lossy().into_owned();
        let outcome = self.run("file.open-file", &[("path", &path)]);
        if outcome == CommandOutcome::Completed { Ok(path) } else { Err(format!("{outcome:?}")) }
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as the user does. What it starts in the background has not run yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments_of(pairs);
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` as [`Self::start`] does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.settle();
        outcome
    }

    /// Does `work` on behalf of an agent, and lets everything it started come to its end.
    pub(crate) fn as_an_agent<T>(&self, work: impl FnOnce(&mut App) -> T) -> T {
        let result = self.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), work));
        self.settle();
        result
    }

    /// Runs the command `id` with the arguments `pairs` as an agent does. What it starts in the background has not run yet.
    pub(crate) fn start_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments_of(pairs);
        let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app);
        self.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), run))
    }

    /// Runs the command `id` as [`Self::start_as_an_agent`] does, and lets everything it started come to its end.
    pub(crate) fn run_as_an_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_as_an_agent(id, pairs);
        self.settle();
        outcome
    }

    /// Gives the active document the focus, as a click on its tab does. Until then it is in the box, where Undo and Delete belong to the text there.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    pub(crate) fn focus_document(&self) {
        let active = field(&self.state("shell.documents"), "active").as_str().unwrap_or_default().to_owned();
        let outcome = self.run("window.activate-document", &[("path", &active)]);
        assert_eq!(outcome, CommandOutcome::Completed, "the document does not get the focus");
    }

    /// Opens the box over the active document and puts `text` into it, as typing does, and lets the search come to its end.
    ///
    /// # Panics
    ///
    /// Panics when there is no such box, which makes the test fail.
    pub(crate) fn find(&self, text: &str) {
        let opened = self.run(QUICK_FIND, &[]);
        assert_eq!(opened, CommandOutcome::Completed, "the box does not open");
        self.choose("text", text);
    }

    /// Gives the choice `choice` of the box the value `value`, and lets the search come to its end.
    ///
    /// # Panics
    ///
    /// Panics when the command refuses, which makes the test fail.
    pub(crate) fn choose(&self, choice: &str, value: &str) {
        let chosen = self.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
        assert_eq!(chosen, CommandOutcome::Completed, "{choice} does not become {value}");
    }

    /// Lets everything that waits happen, also what waits for a moment.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(A_WHILE);
        self.context.run_until_parked();
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the value of the state `state`, or null when there is none.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the entry of the document at `path` in the state of the boxes, or null when it has none.
    pub(crate) fn box_of(&self, path: &str) -> Value {
        self.state(BOXES).as_array().and_then(|all| all.iter().find(|entry| field(entry, "path") == path)).cloned().unwrap_or_default()
    }

    /// Returns the entry of the active document in the state of the boxes, or null when it has none.
    pub(crate) fn active_box(&self) -> Value {
        let active = field(&self.state("shell.documents"), "active").as_str().unwrap_or_default().to_owned();
        self.box_of(&active)
    }

    /// Returns the entry of the active document without how the last step ended, which is the agent's and not the user's (QUICKFIND-044).
    pub(crate) fn box_of_the_user(&self) -> Value {
        let mut shown = self.active_box();
        if let Some(fields) = shown.as_object_mut() {
            fields.remove("lastStep");
        }
        shown
    }

    /// Returns which match is selected and how many there are, as "3 of 17" says it (QUICKFIND-013). Null stands for what is not known.
    pub(crate) fn numbers(&self) -> (Value, Value) {
        let shown = self.active_box();
        (field(&shown, "selectedMatch"), field(&shown, "matchCount"))
    }

    /// Returns the state of the active document's editor, or null when no document is open.
    pub(crate) fn editor(&self) -> Value {
        let documents = self.state("shell.documents");
        let all = field(&documents, "documents").as_array().cloned().unwrap_or_default();
        let active = field(&documents, "active");
        all.iter().find(|document| field(document, "path") == active).map_or(Value::Null, |document| field(document, "state"))
    }

    /// Returns the text of the active document.
    pub(crate) fn text(&self) -> String {
        field(&self.editor(), "text").as_str().unwrap_or_default().to_owned()
    }

    /// Selects the text from `range.start` to `range.end` of the active document, where the caret goes.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    pub(crate) fn select(&self, range: Range<usize>) {
        let outcome = self.run("editor.set-selection", &[("anchor", &range.start.to_string()), ("head", &range.end.to_string())]);
        assert_eq!(outcome, CommandOutcome::Completed, "{range:?} cannot be selected");
    }

    /// Puts the caret of the active document at `offset`, with nothing selected.
    pub(crate) fn place_caret(&self, offset: usize) {
        self.select(offset..offset);
    }

    /// Returns what is selected in the active document, from its start to its end. It is empty where there is only a caret.
    pub(crate) fn selection(&self) -> Range<usize> {
        let selection = field(&self.editor(), "selection");
        let offset = |end: &str| field(&selection, end).as_u64().and_then(|offset| usize::try_from(offset).ok()).unwrap_or(usize::MAX);
        offset("anchor").min(offset("head"))..offset("anchor").max(offset("head"))
    }

    /// Returns how many carets the active document has.
    pub(crate) fn caret_count(&self) -> usize {
        field(&self.editor(), "selections").as_array().map_or(0, Vec::len)
    }

    /// Returns how many places the navigation history has (NAVHIST-020).
    pub(crate) fn place_count(&self) -> usize {
        field(&self.state("shell.navigation-history"), "rows").as_array().map_or(0, Vec::len)
    }

    /// Returns the first line of the active document that is on the screen, counted from 1.
    pub(crate) fn first_visible_line(&self) -> u64 {
        field(&self.editor(), "firstVisibleLine").as_u64().unwrap_or_default()
    }

    /// Returns whether the line `line` of the active document, counted from 1, is on the screen.
    pub(crate) fn is_line_visible(&self, line: u64) -> bool {
        let first = self.first_visible_line();
        let row_count = field(&self.editor(), "visibleRowCount").as_u64().unwrap_or_default();
        (first..first.saturating_add(row_count)).contains(&line)
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(StatusMessage::text).to_string()
    }

    /// Puts another text into the status bar, so that a test can tell whether something is written there.
    pub(crate) fn clear_status(&self) {
        self.context.update(|app| StatusMessage::set(app, StatusMessage::READY));
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.settle();
    }

    /// Returns the texts that were searched for before, the latest first (QUICKFIND-005).
    pub(crate) fn earlier_texts(&self) -> Vec<String> {
        let setting = Setting { name: EARLIER_TEXTS, default: Vec::<String>::new(), description: "" };
        self.context.read(|app| SettingsRegistry::get(app, &setting))
    }

    /// Closes Rustide, which writes what is still due to the settings file.
    pub(crate) fn quit(self) {
        self.context.executor().set_block_on_ticks(10_000..=10_000);
        self.context.quit();
    }

    /// Presses `keys` one after the other in the main window, and lets what they started come to its end.
    pub(crate) fn press(&mut self, keys: &str) {
        if let Some(window) = &mut self.window {
            window.simulate_keystrokes(keys);
        }
        self.settle();
    }

    /// Types `text` in the main window where the focus is, and lets what that started come to its end.
    pub(crate) fn type_text(&mut self, text: &str) {
        if let Some(window) = &mut self.window {
            window.simulate_input(text);
        }
        self.settle();
    }
}

/// Returns the field `name` of `value`, or null when it has none.
fn field(value: &Value, name: &str) -> Value {
    value.get(name).cloned().unwrap_or_default()
}

/// Returns the arguments of a command from `pairs` of names and values.
fn arguments_of(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value))
}

/// Returns where `searched` is in `text`, in order. Case counts, and the places do not overlap.
pub(crate) fn places_of(searched: &str, text: &str) -> Vec<Range<usize>> {
    text.match_indices(searched).map(|(start, found)| start..start + found.len()).collect()
}

/// Returns a text of `line_count` lines, each of which is `line`, except those in `others`, whose numbers count from 1.
pub(crate) fn lines_with(line_count: usize, line: &str, others: &[(usize, &str)]) -> String {
    let line_at = |number: usize| others.iter().find(|(other, _)| *other == number).map_or(line, |(_, text)| *text);
    (1..=line_count).flat_map(|number| [line_at(number), "\n"]).collect()
}
