//! The [`OpenSolutionWork`] type.

use std::path::PathBuf;

use gpui::{App, AsyncApp, Entity, Subscription};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_platform::is_same_path;
use rustide_user_interface::{
    AgentPermissions, AwaitedAnswer, CommandDispatcher, DebugService, FileAccess, OPEN_SOLUTIONS, Question, QuestionAnswer, QuestionKind, SavePurpose,
    SolutionService, changed_files, open_document, restore_packages_after_change, save_changed_files_only, save_documents,
};

use crate::{
    error::AdditionProblem,
    project_work::DEBUGGING,
    stop_signal::{StopReason, StopSignal},
};

/// What an agent needs from the beginning of an addition or a creation to its end, because a project is loaded (NEWPROJ-069, NEWPROJ-098).
pub(crate) const NEEDS: &[&AgentPermission] = &[&OPEN_SOLUTIONS];

/// The answer that saves the solution file and goes on then.
const SAVE_AND_CONTINUE: QuestionAnswer = QuestionAnswer { id: "save", permissions: NEEDS, is_default: false, is_way_out: false };

/// The answer that leaves everything as it is.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// Whether the unsaved edits of the solution file are saved so that a project can be added to it (FILEOP-094, FILEOP-162).
pub(crate) const SAVE_SOLUTION_FILE: QuestionKind = QuestionKind {
    id: "new-project.save-solution-file",
    description: "Whether the unsaved edits of the solution file are saved, so that a project can be added to it.",
    answers: &[SAVE_AND_CONTINUE, CANCEL],
    user_only: None,
};

/// The open solution as long as a project is being got into it. It knows whether that may go on, and has unsaved edits of the solution file saved before.
#[derive(Debug)]
pub(crate) struct OpenSolutionWork {
    /// The service with the open solution.
    pub service: Entity<SolutionService>,
    /// What [`SolutionService::closing_count`] was at the beginning, which tells whether the solution is still open.
    pub closing_count: u64,
    /// The solution file.
    pub solution: PathBuf,
    /// Everything that whoever is behind this must be allowed to use.
    pub places: Vec<PathBuf>,
    /// The name of the project.
    pub project: String,
    /// The title of the question.
    pub title: &'static str,
    /// On whose behalf it goes on: whoever began it, or the agent that answered a person's question.
    pub origin: CommandOrigin,
    /// Stops it, which [`Self::watch`] does when the solution goes.
    pub stop: StopSignal,
    /// Why the packages were not restored after the solution had the project, if they should have been (NEWPROJ-062).
    pub restore_refusal: Option<String>,
}

impl OpenSolutionWork {
    /// Stops this as soon as the solution is closed or replaced (NEWPROJ-075), as long as the returned subscription is kept.
    pub(crate) fn watch(&self, app: &mut App) -> Subscription {
        let (closing_count, stop) = (self.closing_count, self.stop.clone());
        app.observe(&self.service, move |service, watch_app| {
            if service.read(watch_app).closing_count() != closing_count {
                stop.stop(StopReason::Cancelled);
            }
        })
    }

    /// Returns whether the solution is still the one that was open at the beginning.
    pub(crate) fn is_solution_open(&self, app: &App) -> bool {
        self.service.read(app).closing_count() == self.closing_count
    }

    /// Restores the packages, now that the solution has the project, for whoever is behind what runs right now. When nothing is restored, that is no failure,
    /// and [`Self::restore_refusal`] says why. Returns the sentence about that for the status bar when a person is behind it (NEWPROJ-062).
    pub(crate) fn restore_packages(&mut self, app: &mut App) -> Option<String> {
        let mut told = None;
        self.restore_refusal = restore_packages_after_change(app, |reason, _| {
            told = Some(format!("Its packages were not restored, and without them the next build can fail. {reason}"));
        });
        told
    }

    /// Asks whether unsaved edits of the solution file are saved, and saves them, until there are none. From an answer on everything is done on behalf of
    /// whoever counts as giving it.
    ///
    /// # Errors
    ///
    /// Returns that they are not saved, that the solution was closed, that a program is being debugged, or what an agent is told that has lost Open Solutions.
    pub(crate) async fn save_unsaved(&mut self, app: &mut AsyncApp) -> Result<(), AdditionProblem> {
        while app.update(|check_app| self.check_may_go_on(check_app).map(|()| self.is_unsaved(check_app)))? {
            self.ask(app).await?;
            app.update(|check_app| self.check_may_go_on(check_app))?;
            self.save(app).await?;
        }
        Ok(())
    }

    /// Checks what [`Self::is_solution_open`] says.
    ///
    /// # Errors
    ///
    /// Returns that the solution was closed.
    fn check_solution_open(&self, app: &App) -> Result<(), AdditionProblem> {
        let closed = || AdditionProblem::Cancelled(format!("The solution was closed before {} was added.", self.project));
        self.is_solution_open(app).then_some(()).ok_or_else(closed)
    }

    /// Checks that nothing has begun that the project must not be added in, and that the one behind it may still load solutions (MCPOPTIONS-041).
    ///
    /// # Errors
    ///
    /// Returns that the solution was closed, that a program is being debugged, or what an agent is told that has lost Open Solutions meanwhile.
    fn check_may_go_on(&self, app: &mut App) -> Result<(), AdditionProblem> {
        self.check_solution_open(app)?;
        if DebugService::can_stop(app) {
            return Err(AdditionProblem::Failed(DEBUGGING.to_owned()));
        }
        CommandDispatcher::run_for(app, self.origin, |origin_app| AgentPermissions::check_going_on(origin_app, NEEDS)).map_err(AdditionProblem::Failed)
    }

    /// Returns whether the solution file has unsaved edits, in an editor or in a feature such as the Configuration Manager.
    fn is_unsaved(&self, app: &App) -> bool {
        open_document(app, &self.solution).is_some_and(|document| document.is_dirty(app))
            || changed_files(app).iter().any(|path| is_same_path(path, &self.solution))
    }

    /// Returns what checks by their names that whoever is behind what runs then may use all places.
    fn check_names(&self) -> impl Fn(&mut App) -> Result<(), String> + 'static {
        let places = self.places.clone();
        move |app| {
            let access = FileAccess::now(app);
            places.iter().try_for_each(|place| access.check(place, None))
        }
    }

    /// Asks whether the unsaved edits of the solution file are saved. The question goes with the solution (NEWPROJ-075).
    ///
    /// # Errors
    ///
    /// Returns that they are not, that the solution was closed meanwhile, or why nothing can be asked now.
    async fn ask(&mut self, app: &mut AsyncApp) -> Result<(), AdditionProblem> {
        let check = self.check_names();
        let asked = app
            .update(|ask_app| AwaitedAnswer::ask(ask_app, self.question(), move |_, check_app| check(check_app)))
            .map_err(|error| AdditionProblem::Failed(format!("{} was not added: {error}", self.project)))?;
        let answer = self.stop.or_stopped(asked.given()).await;
        app.update(|check_app| self.check_solution_open(check_app))?;
        if let Ok(Some((answer, origin))) = answer
            && answer == SAVE_AND_CONTINUE.id
        {
            self.origin = origin;
            return Ok(());
        }
        Err(AdditionProblem::Cancelled(format!("{} was not added to the solution.", self.project)))
    }

    /// Returns the question.
    fn question(&self) -> Question {
        let file = self.solution.file_name().unwrap_or(self.solution.as_os_str()).to_string_lossy();
        Question {
            kind: SAVE_SOLUTION_FILE.id,
            origin: self.origin,
            title: self.title.into(),
            text: format!("{file} has unsaved edits, and this operation changes the file.").into(),
            items: Vec::new(),
            note: None,
            labels: vec![(SAVE_AND_CONTINUE.id, "Save and Continue".into()), (CANCEL.id, "Cancel".into())],
        }
    }

    /// Saves the solution file wherever it has unsaved edits.
    ///
    /// # Errors
    ///
    /// Returns why not all of them are saved.
    async fn save(&mut self, app: &mut AsyncApp) -> Result<(), AdditionProblem> {
        let purpose = SavePurpose::before(self.check_names());
        let saving = app.update(|save_app| {
            let document = open_document(save_app, &self.solution).filter(|document| document.is_dirty(save_app))?;
            Some(CommandDispatcher::run_for(save_app, self.origin, |origin_app| save_documents(vec![document], purpose, origin_app)))
        });
        if let Some(saving) = saving {
            self.origin = saving.await?.origin;
        }
        let files = [self.solution.clone()];
        let others = app.update(|save_app| CommandDispatcher::run_for(save_app, self.origin, |origin_app| save_changed_files_only(origin_app, &files)));
        for other in others {
            other.await.map_err(AdditionProblem::Failed)?;
        }
        Ok(())
    }
}
