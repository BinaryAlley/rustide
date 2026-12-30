//! [`ReopeningShell`]: the shell of a Rustide that remembers which documents were open with a solution, for the tests of that
//! (specs/shell/solution-folder-state.md).

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, Setting, SettingsRegistry, SolutionDocuments,
    SolutionService, SolutionState, StateRegistry, StatusMessage, register_docking_commands, register_document_editor, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{DocumentPlace, HostLaunchOptions, PlacedSelection, RememberedDocument, RememberedDocuments, fixtures::SolutionOnDisk};
use serde_json::Value;

use crate::remembering_document_view::{Readings, RememberingDocumentView};

/// A Rustide with a fake editor. Dropping it and creating another one for the same solution is a restart without an exit.
pub(crate) struct ReopeningShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// What the editor has read.
    pub(crate) readings: Rc<RefCell<Readings>>,
}

impl ReopeningShell {
    /// Starts a Rustide that remembers things with the key of `files`, with nothing open.
    pub(crate) fn new(files: &SolutionOnDisk) -> Self {
        let shell = Self::without_a_window(files);
        shell.context.update(|app| SolutionDocuments::start(app, &shell.solution, &shell.documents));
        shell
    }

    /// Starts a Rustide as [`Self::new`] does, but like one without a window: nobody asks it to remember documents.
    #[expect(clippy::expect_used, reason = "commands that cannot be registered must fail the test setup")]
    pub(crate) fn without_a_window(files: &SolutionOnDisk) -> Self {
        let context = TestAppContext::single();
        let readings: Rc<RefCell<Readings>> = Rc::default();
        let read = Rc::clone(&readings);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (documents, solution) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).expect("the commands are registered once");
            register_shell_states(app, &solution).expect("the states are registered once");
            register_docking_commands(app, &docking).expect("the commands are registered once");
            let open = Rc::new(move |path, open_app: &mut gpui::App| {
                let view = open_app.new(|view_context| RememberingDocumentView::new(path, &read, view_context));
                DocumentEntry::new(&view, open_app)
            });
            // Every file but one with this ending, which stands for one whose editor is gone.
            let can_open = |path: &Path| path.extension().is_none_or(|ending| ending != "unshown");
            register_document_editor(app, DocumentEditorFactory { id: "remembering", can_open, open });
            SolutionState::start(app, Some(files.key_folder()));
            (documents, solution)
        });
        Self { context, documents, solution, readings }
    }

    /// Lets everything happen that waits for nothing but its turn.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
    }

    /// Lets `seconds` pass.
    pub(crate) fn pass(&self, seconds: u64) {
        self.context.executor().advance_clock(Duration::from_secs(seconds));
        self.settle();
    }

    /// Opens the solution `files` for a person, without waiting for anything.
    pub(crate) fn begin_opening(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |solution, context| solution.open_load(load, context)));
    }

    /// Opens the solution `files` for a person and lets it load.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        self.begin_opening(files);
        self.settle();
    }

    /// Opens the solution `files` for an agent and lets it load.
    pub(crate) fn open_solution_as_agent(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AgentConnectionId::new(1))), |agent_app| {
                self.solution.update(agent_app, |solution, context| solution.open_load(load, context));
            });
        });
        self.settle();
    }

    /// Closes the open solution and lets everything be written.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.settle();
    }

    /// Runs the command `id` with the arguments `pairs`, as a person, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.settle();
        outcome
    }

    /// Opens the documents at `paths`, one after the other.
    pub(crate) fn open(&self, paths: &[&Path]) {
        for path in paths {
            let outcome = self.run("file.open-file", &[("path", &path.to_string_lossy())]);
            assert_eq!(outcome, CommandOutcome::Completed, "path: {}", path.display());
        }
    }

    /// Runs `change` on the well with the open documents.
    pub(crate) fn change_well(&self, change: impl FnOnce(&mut DocumentWell, &mut gpui::Context<'_, DocumentWell>)) {
        self.context.update(|app| self.documents.update(app, change));
        self.settle();
    }

    /// Runs `change` on the view of the document at `path`.
    #[expect(clippy::expect_used, reason = "a document that is not open must fail the test that changes it")]
    pub(crate) fn change_view(&self, path: &Path, change: impl FnOnce(&mut RememberingDocumentView)) {
        self.context.update(|app| {
            let view = self.documents.read(app).find(path).expect("the document is open").view().clone();
            let view = view.downcast::<RememberingDocumentView>().expect("the test's editor has opened it");
            view.update(app, |document, context| {
                change(document);
                context.notify();
            });
        });
        self.settle();
    }

    /// Returns where the user is in the document at `path`.
    pub(crate) fn place(&self, path: &Path) -> Option<DocumentPlace> {
        self.context.read(|app| self.documents.read(app).find(path).and_then(|entry| entry.place(app)))
    }

    /// Returns the names of the open documents in tab order, each after a `*` when it is pinned, and the name of the active one.
    pub(crate) fn tabs(&self) -> (Vec<String>, String) {
        self.context.read(|app| {
            let well = self.documents.read(app);
            let name = |entry: &DocumentEntry| entry.title(app).to_string();
            let tabs = well.documents().into_iter().map(|entry| if well.is_pinned(entry.path()) { format!("*{}", name(entry)) } else { name(entry) });
            (tabs.collect(), well.active().map_or_default(name))
        })
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns the value of the state `state`.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Turns `setting` on or off.
    pub(crate) fn set(&self, setting: &Setting<bool>, is_on: bool) {
        self.context.update(|app| SettingsRegistry::set(app, setting, is_on));
        self.settle();
    }

    /// Lets the reading of `path` end.
    pub(crate) fn end_reading(&self, path: &Path) {
        let turn = self.readings.borrow_mut().under_way.remove(path);
        assert!(turn.is_some(), "{} is not being read", path.display());
        drop(turn);
        self.settle();
    }
}

/// Returns the place with a caret in line `line`, which is also the first one in view.
pub(crate) fn place_at(line: usize) -> DocumentPlace {
    let end = TextPosition::new(LineIndex::new(line), ByteOffset::new(2));
    DocumentPlace { selections: vec![PlacedSelection { anchor: end, head: end }], main: 0, first_line: LineIndex::new(line), first_column: 3 }
}

/// Remembers the documents at `paths` for the solution `files`, as if they had been open with it: none is pinned, and those further in front were used later.
#[expect(clippy::expect_used, reason = "documents that cannot be remembered must fail the test that needs them")]
pub(crate) fn remember(files: &SolutionOnDisk, paths: &[&Path]) {
    let document = |(recency, path): (usize, &&Path)| RememberedDocument { path: path.to_path_buf(), is_pinned: false, recency, place: None, floating: None };
    let remembered = RememberedDocuments { documents: paths.iter().enumerate().map(document).collect() };
    remembered.write(&files.state_folder()).expect("the folder is writable");
}

/// Returns the names of the documents that are remembered for the solution `files`, in tab order.
pub(crate) fn remembered(files: &SolutionOnDisk) -> Vec<String> {
    let documents = RememberedDocuments::read(&files.state_folder()).unwrap_or_default().documents;
    documents.iter().map(|document| document.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect()
}
