//! The [`EditorFixture`]: a shell with the text editor registered, and a folder of files to open in it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext, TestDispatcher, VisualTestContext};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_editor::{BracketPair, IndentationProvider, OpeningBraceStyle, StructureProvider};
use rustide_editor_view::{LanguageSupport, register_language, register_symbol_results_window, register_text_editor};
use rustide_language::{LanguageService, fixtures::FakeLanguageService};
use rustide_syntax::{Classifier, fixtures::FakeClassifier};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockArea, DockingService, DocumentWell, DocumentWellView, MainWindow, Setting, SettingsRegistry, SolutionService,
    StateRegistry, StatusMessage, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, SolutionFile, SolutionLoad, SolutionLoadEvent};
use serde_json::Value;
use tempfile::TempDir;

/// How long the tests wait for the editor to work out the structure again after an edit.
const STRUCTURE_WAIT: Duration = Duration::from_millis(500);

/// How long the tests wait for the editor to classify the text after it was opened or changed.
const CLASSIFICATION_WAIT: Duration = Duration::from_millis(500);

/// How long the tests let the text stay still, so that the editor asks for the semantic classification of the lines in
/// view: longer than any "short while" the semantic pass waits for.
const SEMANTIC_WAIT: Duration = Duration::from_secs(2);

/// The most rounds of [`SEMANTIC_WAIT`] the tests let pass while the editor keeps asking for more of the text to be
/// classified by meaning: more than the requests any test's text needs.
const SEMANTIC_ROUNDS: usize = 64;

/// How long the tests let pass after typing, so that a completion list the typing asks for can open: longer than the
/// short moment the list may take to appear (COMPLETION-001), shorter than the delay before the description box shows.
const COMPLETION_WAIT: Duration = Duration::from_millis(200);

/// How long the tests let the completion list's selection stay still, so that the description box asks for the
/// selected item's description: longer than the delay of about 0.4 s before it shows (COMPLETION-140).
const DESCRIPTION_WAIT: Duration = Duration::from_secs(1);

/// A shell with the text editor registered, the test's application, and a temporary folder for its files.
pub(crate) struct EditorFixture {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The folder the test's files are in; removed when the fixture is dropped.
    folder: TempDir,
}

impl EditorFixture {
    /// Creates the shell and registers the text editor.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_settings_folder(None)
    }

    /// Creates the shell and registers the text editor, with the settings file in `settings_folder` read, or no settings file at all.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_settings_folder(settings_folder: Option<&Path>) -> Result<Self, String> {
        Self::in_context(TestAppContext::single(), settings_folder)
    }

    /// Creates the shell and registers the text editor, without a settings file. What waits in the background goes on in an order that `seed` decides.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_seed(seed: u64) -> Result<Self, String> {
        Self::in_context(TestAppContext::build(TestDispatcher::new(seed), None), None)
    }

    /// Creates the shell in `context` and registers the text editor, with the settings file in `settings_folder` read, or no settings file at all.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn in_context(context: TestAppContext, settings_folder: Option<&Path>) -> Result<Self, String> {
        let (documents, docking, registered) = context.update(|app| {
            if let Some(settings_folder) = settings_folder {
                SettingsRegistry::start(app, Some(settings_folder.to_path_buf()));
            }
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            let registered = register_shell_commands(app, &solution, &documents)
                .and_then(|()| register_text_editor(app))
                .map_err(|error| error.to_string())
                .and_then(|()| register_symbol_results_window(app, &docking).map_err(|error| error.to_string()));
            let registered = registered.and_then(|()| register_shell_states(app, &solution).map_err(str::to_owned));
            (documents, docking, registered)
        });
        registered?;
        context.run_until_parked();
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        Ok(Self { context, documents, docking, folder })
    }

    /// Opens a window that shows the documents, and lets it draw. Without it, as most tests use the fixture, no document is ever drawn.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let documents = self.documents.clone();
        let (_view, window) = self.context.add_window_view(move |window, window_context| DocumentWellView::new(documents, window, window_context));
        window.run_until_parked();
        window.clone()
    }

    /// Opens a window that shows the documents inside the dock area with the tool windows, and lets it draw.
    pub(crate) fn open_dock_window(&mut self) -> VisualTestContext {
        let docking = self.docking.clone();
        let documents = self.documents.clone();
        let (_area, window) = self.context.add_window_view(move |window, window_context| DockArea::new(docking, documents, window, window_context));
        window.run_until_parked();
        window.clone()
    }

    /// Opens the main window, makes it the active one and lets it draw.
    pub(crate) fn open_main_window(&mut self) -> VisualTestContext {
        let (documents, docking) = (self.documents.clone(), self.docking.clone());
        let solution = self.context.update(|app| app.new(|_| SolutionService::new(HostLaunchOptions::from_environment())));
        let (_main, window) = self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.update(|active, _| active.activate_window());
        window.run_until_parked();
        window.clone()
    }

    /// Gives the setting `name` the value `value`, as the user chose it, and lets everything happen that follows from it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.context.run_until_parked();
    }

    /// Returns the names of the settings that are registered, each with a description.
    pub(crate) fn setting_names(&self) -> Vec<&'static str> {
        let settings = self.context.read(SettingsRegistry::settings);
        settings.into_iter().filter(|(_, description)| !description.is_empty()).map(|(name, _)| name).collect()
    }

    /// Closes Rustide, which writes what is still due to the settings file.
    pub(crate) fn quit(self) {
        self.context.executor().set_block_on_ticks(10_000..=10_000);
        self.context.quit();
    }

    /// Writes `bytes` to the file `name` in the folder and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> Result<PathBuf, String> {
        let path = self.folder.path().join(name);
        fs::write(&path, bytes).map_err(|error| error.to_string())?;
        Ok(path)
    }

    /// Opens the file `name` holding `text` and waits until it has loaded and its structure is known.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written or opened.
    pub(crate) fn open(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.file(name, text)?;
        let outcome = self.run("file.open-file", &[("path", &path.to_string_lossy())]);
        if outcome == CommandOutcome::Completed { Ok(path) } else { Err(format!("{outcome:?}")) }
    }

    /// Opens the solution that `text` says in the file `Shop.slnx` of the folder, and tells of its projects with `events`. The file itself is not written.
    ///
    /// # Errors
    ///
    /// Returns why the solution could not be read or opened.
    pub(crate) fn open_solution(&self, text: &str, events: impl IntoIterator<Item = SolutionLoadEvent>) -> Result<(), String> {
        let solution_file = SolutionFile::parse(&self.folder.path().join("Shop.slnx"), text).map_err(|error| error.to_string())?;
        let solution = self.context.read(SolutionService::main).ok_or("the shell has no solution")?;
        let (sender, received) = async_channel::unbounded();
        let load = SolutionLoad::with_events(received);
        self.context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
        for event in [SolutionLoadEvent::SolutionRead(solution_file)].into_iter().chain(events).chain([SolutionLoadEvent::Finished]) {
            sender.try_send(event).map_err(|error| error.to_string())?;
        }
        self.settle();
        Ok(())
    }

    /// Runs the command `id` with `arguments`, as automation does.
    pub(crate) fn run(&self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let id = CommandId::new(id);
        let outcome = self.context.update(|app| CommandDispatcher::run(id, &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Gives `answer` to the question that the command with the outcome `asked` opened, or returns `None` when it opened none.
    pub(crate) fn answer_question(&self, asked: &CommandOutcome, answer: &str) -> Option<CommandOutcome> {
        let CommandOutcome::Asked { question } = asked else { return None };
        Some(self.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]))
    }

    /// Lets the structure be worked out again after edits.
    pub(crate) fn wait_for_structure(&self) {
        self.context.executor().advance_clock(STRUCTURE_WAIT);
        self.context.run_until_parked();
    }

    /// Registers `classifier` as the classifier of C# files (`.cs`), after the text editor's own registrations.
    pub(crate) fn classify_csharp_with(&self, classifier: &Arc<FakeClassifier>) {
        let registered: Arc<dyn Classifier> = Arc::<FakeClassifier>::clone(classifier);
        self.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: None,
                    line_comment: None,
                    classifier: Some(registered),
                    language_service: None,
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: None,
                },
            );
        });
    }

    /// Registers `provider` as the structure provider of the files `can_handle` accepts, after the text editor's own registrations.
    pub(crate) fn register_structure_provider(&self, can_handle: fn(&Path) -> bool, provider: Arc<dyn StructureProvider>) {
        self.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle,
                    structure_provider: Some(provider),
                    line_comment: None,
                    classifier: None,
                    language_service: None,
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: None,
                },
            );
        });
    }

    /// Registers `indentation_provider` and `bracket_pairs` for the files `can_handle` accepts, after the text editor's
    /// own registrations, as a language that edits those files would.
    pub(crate) fn register_editing(
        &self,
        can_handle: fn(&Path) -> bool,
        indentation_provider: Option<Arc<dyn IndentationProvider>>,
        bracket_pairs: Option<&'static [BracketPair]>,
    ) {
        self.register_editing_in_brace_style(can_handle, indentation_provider, bracket_pairs, None);
    }

    /// Registers `indentation_provider`, `bracket_pairs` and `opening_brace_style` for the files `can_handle` accepts,
    /// after the text editor's own registrations, as a language that edits those files would.
    pub(crate) fn register_editing_in_brace_style(
        &self,
        can_handle: fn(&Path) -> bool,
        indentation_provider: Option<Arc<dyn IndentationProvider>>,
        bracket_pairs: Option<&'static [BracketPair]>,
        opening_brace_style: Option<OpeningBraceStyle>,
    ) {
        self.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle,
                    structure_provider: None,
                    line_comment: None,
                    classifier: None,
                    language_service: None,
                    indentation_provider,
                    bracket_pairs,
                    opening_brace_style,
                    new_file_contents: None,
                },
            );
        });
    }

    /// Registers `classifier` as the language service of C# files (`.cs`), after the text editor's own registrations.
    pub(crate) fn classify_csharp_semantically_with(&self, classifier: &Arc<FakeLanguageService>) {
        let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(classifier);
        self.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: None,
                    line_comment: None,
                    classifier: None,
                    language_service: Some(registered),
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: None,
                },
            );
        });
    }

    /// Lets the text stay still long enough for the editor to ask for its semantic classification, and lets an answer
    /// that is ready be taken.
    pub(crate) fn wait_for_semantic_classifications(&self) {
        self.context.executor().advance_clock(SEMANTIC_WAIT);
        self.context.run_until_parked();
    }

    /// Lets the text stay still round after round, until a round brings `language_service` no new classify call, so
    /// that every request the editor makes for the current text has been made and, unless answers are held, answered.
    /// Stops after [`SEMANTIC_ROUNDS`] rounds.
    pub(crate) fn wait_for_whole_semantic_classification(&self, language_service: &FakeLanguageService) {
        let mut call_count = language_service.classify_calls().len();
        for _ in 0..SEMANTIC_ROUNDS {
            self.wait_for_semantic_classifications();
            let new_call_count = language_service.classify_calls().len();
            if new_call_count == call_count {
                return;
            }
            call_count = new_call_count;
        }
    }

    /// Runs whatever is ready to run, such as taking an answer that just arrived, without letting any time pass.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
    }

    /// Types `text` one character at a time, as the keyboard does, then lets the completion list that the typing asks
    /// for open.
    pub(crate) fn type_text(&self, text: &str) {
        for character in text.chars() {
            self.run("editor.insert-text", &[("text", &character.to_string())]);
        }
        self.wait_for_completion();
    }

    /// Lets a completion list that was asked for open, without letting its description show.
    pub(crate) fn wait_for_completion(&self) {
        self.context.executor().advance_clock(COMPLETION_WAIT);
        self.context.run_until_parked();
    }

    /// Lets the completion list's selection stay still long enough for its description to be asked for, and lets an
    /// answer that is ready be taken.
    pub(crate) fn wait_for_description(&self) {
        self.context.executor().advance_clock(DESCRIPTION_WAIT);
        self.context.run_until_parked();
    }

    /// Returns the active document's completion list, as automation reads it: `null` while no list is open.
    pub(crate) fn completion_list(&self) -> Value {
        self.state().get("completionList").cloned().unwrap_or(Value::Null)
    }

    /// Returns the registered command `id`, as automation lists it.
    pub(crate) fn command(&self, id: &'static str) -> Option<Command> {
        self.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)))
    }

    /// Lets the text be classified after it was opened or changed.
    pub(crate) fn wait_for_classifications(&self) {
        self.context.executor().advance_clock(CLASSIFICATION_WAIT);
        self.context.run_until_parked();
    }

    /// Returns the active document's state, as automation reads it.
    pub(crate) fn state(&self) -> Value {
        let documents = self.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
        let active = documents.get("active").cloned().unwrap_or(Value::Null);
        documents
            .get("documents")
            .and_then(Value::as_array)
            .and_then(|all| all.iter().find(|document| document.get("path") == Some(&active)))
            .and_then(|document| document.get("state"))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Returns the `shell.navigation-history` state, as automation reads it.
    pub(crate) fn navigation_history(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, "shell.navigation-history")).unwrap_or(Value::Null)
    }

    /// Returns the path of the active document, as automation reads it.
    pub(crate) fn active_path(&self) -> Option<String> {
        let documents = self.context.read(|app| StateRegistry::read(app, "shell.documents"))?;
        documents.get("active").and_then(Value::as_str).map(str::to_owned)
    }

    /// Returns the active document's text.
    pub(crate) fn text(&self) -> String {
        self.state().get("text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns the active document's selection as (anchor, head).
    pub(crate) fn selection(&self) -> (u64, u64) {
        let state = self.state();
        let offset = |name: &str| state.get("selection").and_then(|selection| selection.get(name)).and_then(Value::as_u64).unwrap_or(u64::MAX);
        (offset("anchor"), offset("head"))
    }

    /// Returns the version of the active document's text, or `u64::MAX` when the state has none.
    pub(crate) fn version(&self) -> u64 {
        self.state().get("version").and_then(Value::as_u64).unwrap_or(u64::MAX)
    }

    /// Returns whether the active document is still loading or failed, rather than open.
    pub(crate) fn status(&self) -> String {
        self.state().get("status").and_then(Value::as_str).unwrap_or_default().to_owned()
    }
}
