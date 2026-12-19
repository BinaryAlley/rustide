//! The [`FakeSolutionLoad`] type.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

use async_channel::{Receiver, Sender};
use rustide_host_protocol::ProjectEvaluationOutcome;

use crate::{SolutionFile, SolutionLoad, SolutionLoadEvent, SolutionSession, SolutionTree, WorkspaceError, fixtures::fake_host_program::project_of};

/// A solution load that the test plays: each event arrives when the test sends it, so a test decides what arrives while
/// something else is going on. Nothing is read from disk and no language host is started.
///
/// The solution holds the solution folder `docs`, with the file `readme.md`, and projects named `Project000`, `Project001`
/// and so on. An evaluated project holds one file, `Program.cs`, in the project's folder.
#[derive(Debug)]
pub struct FakeSolutionLoad {
    /// The solution being loaded.
    solution: SolutionFile,
    /// Where the test's events go.
    sender: Sender<SolutionLoadEvent>,
    /// Where the load takes the events from. It stays open here, so that events sent after the load was dropped are lost
    /// the way a real load's late events are.
    events: Receiver<SolutionLoadEvent>,
    /// The solution as every event sent so far leaves it; `None` until the solution was read.
    session: RefCell<Option<SolutionSession>>,
}

impl FakeSolutionLoad {
    /// Creates a load of a solution named `name` with `project_count` projects, of which nothing has arrived yet.
    ///
    /// # Panics
    ///
    /// Panics when `name` does not make a valid solution file, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a fixture that cannot make its solution must fail the test that asked for it")]
    pub fn new(name: &str, project_count: usize) -> Self {
        let projects: Vec<String> = (0..project_count).map(|index| format!("<Project Path=\"{0}/{0}.csproj\" />", project_name(index))).collect();
        let text = format!("<Solution><Folder Name=\"/docs/\"><File Path=\"readme.md\" /></Folder>{}</Solution>", projects.concat());
        let path = Path::new("/solutions").join(name).join(format!("{name}.slnx"));
        let solution = SolutionFile::parse(&path, &text).expect("the generated solution file is valid");
        let (sender, events) = async_channel::unbounded();
        Self { solution, sender, events, session: RefCell::new(None) }
    }

    /// Returns the load that receives what the test sends. Take it once: two loads would share the events between them.
    pub fn load(&self) -> SolutionLoad {
        SolutionLoad::with_events(self.events.clone())
    }

    /// Returns the project file of the project `index`.
    pub fn project_path(&self, index: usize) -> PathBuf {
        self.solution.folder().join(project_name(index)).join(format!("{}.csproj", project_name(index)))
    }

    /// Returns the file the project `index` holds once it is evaluated.
    pub fn project_file(&self, index: usize) -> PathBuf {
        self.solution.folder().join(project_name(index)).join("Program.cs")
    }

    /// Reports that the solution file was read.
    pub fn read_solution(&self) {
        *self.session.borrow_mut() = Some(SolutionSession::new(self.solution.clone()));
        self.send(SolutionLoadEvent::SolutionRead(self.solution.clone()));
    }

    /// Reports the project `index` as evaluated.
    pub fn evaluate_project(&self, index: usize) {
        self.report_project(index, ProjectEvaluationOutcome::Evaluated { project: Box::new(project_of(&[&self.project_file(index)])) });
    }

    /// Reports that the project `index` could not be evaluated.
    pub fn fail_project(&self, index: usize) {
        self.report_project(index, ProjectEvaluationOutcome::Failed { message: "the project is broken".to_owned() });
    }

    /// Reports that every project was reported.
    pub fn finish(&self) {
        self.send(SolutionLoadEvent::Finished);
    }

    /// Reports that loading stopped because the language host did.
    pub fn stop(&self) {
        let error = WorkspaceError::HostStartFailed { reason: "the host is gone".to_owned() };
        if let Some(session) = self.session.borrow_mut().as_mut() {
            session.fail_loading_projects(&error.to_string());
        }
        self.send(SolutionLoadEvent::Failed(error));
    }

    /// Returns the tree built directly from the state that every event sent so far leaves the solution in; `None` until the
    /// solution was read.
    pub fn expected_tree(&self) -> Option<SolutionTree> {
        self.session.borrow().as_ref().map(SolutionSession::build_tree)
    }

    /// Reports `outcome` for the project `index`.
    fn report_project(&self, index: usize, outcome: ProjectEvaluationOutcome) {
        let project_path = self.project_path(index);
        if let Some(session) = self.session.borrow_mut().as_mut() {
            session.apply_project_outcome(&project_path, outcome.clone());
        }
        self.send(SolutionLoadEvent::ProjectEvaluated { project_path, outcome });
    }

    /// Sends `event` to the load.
    #[expect(clippy::expect_used, reason = "the channel has no limit and this value keeps its receiver, so sending cannot fail")]
    fn send(&self, event: SolutionLoadEvent) {
        self.sender.try_send(event).expect("the fake keeps the receiver open");
    }
}

/// Returns the name of the project `index`. Names sort in the order of their indexes.
fn project_name(index: usize) -> String {
    format!("Project{index:03}")
}
