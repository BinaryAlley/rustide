//! [`EditShell`]: the workbench with a window and files of its own, for the tests of the Edit menu and of Undo and Redo.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{ClipboardItem, Modifiers, TestAppContext, VisualTestContext, Window};
use rustide::{Workbench, main_window_bounds, open_main_window};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_git::GitServiceOptions;
use rustide_user_interface::{CommandDispatcher, LanguageHost, SolutionService, SolutionState, StateRegistry};
use rustide_workspace::{HostLaunchOptions, fixtures::persons_clearance};
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// Focuses the Solution Explorer's search box.
const SEARCH: &str = "solution-explorer.search";

/// More questions than it takes until Rustide gives up starting a language host that is not there.
const MOST_STARTS: usize = 100;

/// A place in the main window that can hold the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// The active document.
    Document,
    /// The Solution Explorer's tree.
    Tree,
    /// The Solution Explorer's search box.
    SearchBox,
    /// Nothing holds it.
    Nowhere,
}

/// The folder in [`EditShell::folder`] that stands for what belongs to this computer. The key that marks what Rustide remembers of the solution is there.
pub(crate) const COMPUTER_FOLDER: &str = "computer";

/// The workbench with an empty solution open, its main window, and a folder of files to open in it. It remembers things about the solution, as Rustide does.
pub(crate) struct EditShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// The folder the files are in.
    folder: PathBuf,
    /// The same folder when the shell made it itself; removed when the shell is dropped.
    _temporary: Option<tempfile::TempDir>,
    /// What the window shows.
    pub(crate) workbench: Workbench,
}

impl EditShell {
    /// Creates the workbench, opens an empty solution and the main window, and waits until both are there.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the solution's file or the window could not be made.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Self::with_solution("<Solution />", git_that_reads_nothing())
    }

    /// Creates the workbench, whose repository is read as `git_options` say, opens a solution whose file holds `solution_text` and the main window, and waits
    /// until both are there.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the solution's file or the window could not be made.
    pub(crate) fn with_solution(solution_text: &str, git_options: GitServiceOptions) -> Result<Self, Box<dyn Error>> {
        let temporary = tempfile::tempdir()?;
        let shell = Self::in_folder(temporary.path().to_owned(), solution_text, git_options)?;
        Ok(Self { _temporary: Some(temporary), ..shell })
    }

    /// Creates the workbench as [`EditShell::with_solution`] does, with the solution in `folder`, which the caller has made and removes.
    ///
    /// # Errors
    ///
    /// Returns why the workbench, the solution's file or the window could not be made.
    pub(crate) fn in_folder(folder: PathBuf, solution_text: &str, git_options: GitServiceOptions) -> Result<Self, Box<dyn Error>> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let workbench = context.update(|app| {
            SolutionState::start(app, Some(folder.join(COMPUTER_FOLDER)));
            Workbench::create_with_git(app, options, git_options)
        })?;
        let solution = folder.join("Sample.slnx");
        fs::write(&solution, solution_text)?;
        let (signal, loaded) = async_channel::bounded::<()>(1);
        let _subscription = context.update(|app| {
            app.observe(&workbench.solution, move |service, observer_app| {
                let current: &SolutionService = service.read(observer_app);
                if current.tree().is_some() && !current.is_loading() {
                    signal.close();
                }
            })
        });
        let arguments = CommandArguments::default().with("path", solution.to_string_lossy());
        context.update(|app| CommandDispatcher::run(CommandId::new("file.open-project-solution"), &arguments, app));
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(loaded.recv());
        wait_for_the_end_of_the_language_host(&context, &folder)?;
        context.update(|app| {
            let bounds = main_window_bounds(app, false);
            open_main_window(app, &workbench, bounds);
        });
        context.run_until_parked();
        let window_handle = context.windows().into_iter().next().ok_or("the main window did not open")?;
        let mut window = VisualTestContext::from_window(window_handle, &context);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        Ok(Self { context, window, folder, _temporary: None, workbench })
    }

    /// Returns the solution's folder, which the files are in.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// Writes `text` to the file `name`, opens it in the text editor, which then has the focus, and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    pub(crate) fn open(&self, name: &str, text: &str) -> Result<String, Box<dyn Error>> {
        let path = self.folder.join(name);
        fs::write(&path, text)?;
        let path = path.to_string_lossy().into_owned();
        self.run("file.open-file", &[("path", &path)]);
        Ok(path)
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Lets everything that waits happen, also what waits for a moment, such as searching again after an edit.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(2));
        self.context.run_until_parked();
    }

    /// Moves the keyboard focus to `place`.
    pub(crate) fn focus(&mut self, place: Place) {
        match place {
            Place::Document => {
                let path = self.state("shell.documents").get("active").and_then(Value::as_str).unwrap_or_default().to_owned();
                self.run("window.activate-document", &[("path", &path)]);
            }
            Place::Tree => drop(self.run("view.solution-explorer", &[])),
            Place::SearchBox => drop(self.run(SEARCH, &[])),
            Place::Nowhere => self.window.update(Window::blur),
        }
        self.window.run_until_parked();
    }

    /// Lets the window Find in Files open in the main window from now on, and leaves it closed. At first it floats in a window of its own, which neither the
    /// keys of the tests nor a command for the field in use of the main window reach.
    pub(crate) fn dock_find_in_files(&self) {
        self.run("edit.find-in-files", &[]);
        self.run("window.dock", &[("toolWindow", "find-in-files")]);
        self.settle();
        // The box gives up the focus while the window is still drawn.
        let active = self.state("shell.documents").get("active").and_then(Value::as_str).unwrap_or_default().to_owned();
        self.run("window.activate-document", &[("path", &active)]);
        self.settle();
        self.run("window.close-tool-window", &[("toolWindow", "find-in-files")]);
        self.settle();
    }

    /// Returns whether the box for the text in the window Find in Files has the keyboard focus, so that keys and the commands for the field in use reach it.
    pub(crate) fn is_in_find_in_files(&self) -> bool {
        self.state("find-in-files.window").get("focusedControl").is_some_and(|control| control == "text")
    }

    /// Presses `keys` and lets what they started settle.
    pub(crate) fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Clicks the middle of the element with the debug selector `selector`, and returns whether it is drawn.
    pub(crate) fn click(&mut self, selector: &'static str) -> bool {
        let Some(bounds) = self.window.debug_bounds(selector) else { return false };
        self.window.simulate_click(bounds.center(), Modifiers::none());
        self.window.run_until_parked();
        true
    }

    /// Puts `text` on the clipboard.
    pub(crate) fn copy_to_clipboard(&self, text: &str) {
        self.context.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
    }

    /// Returns the text on the clipboard, or `None` when it holds none.
    pub(crate) fn clipboard(&self) -> Option<String> {
        self.context.read_from_clipboard().and_then(|item| item.text())
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the active document's editor.
    pub(crate) fn editor(&self) -> Value {
        let documents = self.state("shell.documents");
        let active = documents.get("active").cloned().unwrap_or_default();
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().find(|document| document.get("path") == Some(&active)).and_then(|document| document.get("state")).cloned().unwrap_or_default()
    }

    /// Returns the text of the active document.
    pub(crate) fn text(&self) -> String {
        self.editor().get("text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns the text in the Solution Explorer's search box.
    pub(crate) fn search_text(&self) -> String {
        self.state("solution-explorer.tree").pointer("/search/text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Returns the rows of the Edit menu, as the `shell.menus` state lists them.
    pub(crate) fn edit_menu(&self) -> Vec<Value> {
        self.menu("Edit")
    }

    /// Returns the rows of the menu `label`, as the `shell.menus` state lists them.
    pub(crate) fn menu(&self, label: &str) -> Vec<Value> {
        let menus = self.state("shell.menus").as_array().cloned().unwrap_or_default();
        let found = menus.into_iter().find(|menu| menu.get("label") == Some(&json!(label))).unwrap_or_default();
        found.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    }
}

/// Returns the message of `outcome`, or an empty text when it has none.
pub(crate) fn message_of(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => message,
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => "",
    }
}

/// Returns everything that whoever ran a command reads in `outcome`. The form for debugging alone leaves out why a command failed, so neither a text that must
/// not be told nor a difference between two reasons would be found in it.
pub(crate) fn told_by(outcome: &CommandOutcome) -> String {
    format!("{outcome:?} {}", message_of(outcome))
}

/// Waits until Rustide has given up starting the language host, which the tests do not have, for the solution in `folder`. Until then the status bar can say at
/// any time that it stopped, as it is started on a thread of its own. Afterwards nothing starts it but a solution that is opened.
///
/// # Errors
///
/// Returns that there is no client of a language host, or that Rustide does not give up.
pub(crate) fn wait_for_the_end_of_the_language_host(context: &TestAppContext, folder: &Path) -> Result<(), &'static str> {
    let host = context.read(LanguageHost::client).ok_or("the workbench has no language host")?;
    let has_given_up = (0..MOST_STARTS).any(|_| {
        let answer =
            context.foreground_executor().block_test(host.evaluate_project(&folder.join("Sample.slnx"), &folder.join("Missing.csproj"), persons_clearance()));
        answer.is_err_and(|error| error.to_string().contains("no longer started"))
    });
    context.run_until_parked();
    has_given_up.then_some(()).ok_or("the language host is still started")
}
