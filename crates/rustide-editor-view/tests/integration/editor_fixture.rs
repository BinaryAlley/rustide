//! The [`EditorFixture`]: a shell with the text editor registered, and a folder of files to open in it.

use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_syntax::{
    Classifier, SemanticClassifier,
    fixtures::{FakeClassifier, FakeSemanticClassifier},
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StateRegistry, StatusMessage, register_shell_commands};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;
use tempfile::TempDir;

/// How long the tests wait for the editor to work out the structure again after an edit.
const STRUCTURE_WAIT: Duration = Duration::from_millis(500);

/// How long the tests wait for the editor to classify the text after it was opened or changed.
const CLASSIFICATION_WAIT: Duration = Duration::from_millis(500);

/// How long the tests let the text stay still, so that the editor asks for the semantic classification of the lines in
/// view: longer than any "short while" the semantic pass waits for.
const SEMANTIC_WAIT: Duration = Duration::from_secs(2);

/// A shell with the text editor registered, the test's application, and a temporary folder for its files.
pub(crate) struct EditorFixture {
    /// The application.
    pub(crate) context: TestAppContext,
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
        let context = TestAppContext::single();
        let registered = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(HostLaunchOptions::from_environment()));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).and_then(|()| register_text_editor(app))
        });
        registered.map_err(|error| error.to_string())?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        Ok(Self { context, folder })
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

    /// Runs the command `id` with `arguments`, as automation does.
    pub(crate) fn run(&self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let id = CommandId::new(id);
        let outcome = self.context.update(|app| CommandDispatcher::run(id, &arguments, app));
        self.context.run_until_parked();
        outcome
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
                    semantic_classifier: None,
                },
            );
        });
    }

    /// Registers `classifier` as the semantic classifier of C# files (`.cs`), after the text editor's own registrations.
    pub(crate) fn classify_csharp_semantically_with(&self, classifier: &Arc<FakeSemanticClassifier>) {
        let registered: Arc<dyn SemanticClassifier> = Arc::<FakeSemanticClassifier>::clone(classifier);
        self.context.update(|app| {
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: None,
                    line_comment: None,
                    classifier: None,
                    semantic_classifier: Some(registered),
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

    /// Runs whatever is ready to run, such as taking an answer that just arrived, without letting any time pass.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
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

    /// Returns whether the active document is still loading or failed, rather than open.
    pub(crate) fn status(&self) -> String {
        self.state().get("status").and_then(Value::as_str).unwrap_or_default().to_owned()
    }
}
