//! The [`AdditionRun`] type.

use std::slice;

use gpui::{App, AsyncApp, Entity};
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_platform::is_same_path;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DebugService, DocumentEntry, FileAccess, OPEN_SOLUTIONS, OpenSolutionSaves, Question, QuestionAnswer, QuestionError,
    QuestionKind, QuestionService, SaveProblem, SavePurpose, SolutionService, WaitingAccess, changed_files, follow_changed_files, main_document_well,
    open_document, restore_packages_after_change, save_changed_files_only, save_documents,
};

use crate::{addition_log::AdditionResult, error::AdditionProblem, wanted_project::WantedProject};

/// What an agent needs from the beginning of an addition to its end, because the project is loaded (NEWPROJ-069).
const NEEDS: &[&AgentPermission] = &[&OPEN_SOLUTIONS];

/// The answer that saves the solution file and adds the project then.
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

/// Why no project is added while a program is being debugged (NEWPROJ-066).
pub(crate) const DEBUGGING: &str = "A program is being debugged, so no project can be added until the debugging session has ended.";

/// The adding of one project from its beginning to its end.
#[derive(Debug)]
pub(crate) struct AdditionRun {
    /// The service with the open solution.
    pub service: Entity<SolutionService>,
    /// What [`SolutionService::closing_count`] was at the beginning, which tells whether the solution is still open.
    pub closing_count: u64,
    /// The project.
    pub wanted: WantedProject,
    /// On whose behalf it goes on: whoever began it, or the agent that answered a person's question.
    pub origin: CommandOrigin,
    /// Why the packages were not restored after the project was added, if they should have been (NEWPROJ-062).
    pub restore_refusal: Option<String>,
}

impl AdditionRun {
    /// Adds the project and returns what the status bar has said about it, unless the solution was closed. The disk is only used on background threads.
    ///
    /// # Errors
    ///
    /// Returns why the project was not added. The solution file is as it was then, or has only the edits that somebody wanted saved.
    pub(crate) async fn carry_out(&mut self, app: &mut AsyncApp) -> Result<String, AdditionProblem> {
        let (access, detection) = app.update(|access_app| (FileAccess::of(access_app, self.origin), OpenSolutionSaves::now(access_app).detection()));
        let wanted = self.wanted.clone();
        let added = app.background_executor().spawn(async move { wanted.examine(&access, detection) }).await?;
        while app.update(|check_app| self.check_may_go_on(check_app).map(|()| self.is_unsaved(check_app)))? {
            self.ask(app).await?;
            app.update(|check_app| self.check_may_go_on(check_app))?;
            self.save(app).await?;
        }
        // Rustide waits for the file when it exits, as for one that is saved. What an agent writes is noted as the agent's (NEWPROJ-069).
        let ((access_now, following), saves, under_way) = app.update(|write_app| {
            let under_way = DocumentEntry::saves(write_app).begin();
            CommandDispatcher::run_for(write_app, self.origin, |origin_app| {
                (WaitingAccess::follow_with(origin_app, NEEDS), OpenSolutionSaves::now(origin_app), under_way)
            })
        });
        let written = self.wanted.clone();
        let solution = app.background_executor().spawn(async move { written.write(&added, &access_now, &saves) }).await?;
        drop((following, under_way));
        let mut message = format!("{} was added to the solution.", self.wanted.name());
        app.update(|taking_app| {
            if let Some(documents) = main_document_well(taking_app) {
                // A tab with the solution file shows what is in it now (FILEOP-094).
                follow_changed_files(&documents, slice::from_ref(&self.wanted.solution), taking_app);
            }
            if self.is_solution_open(taking_app) {
                // Before the solution is told: when it has to wait for a person, it says so, and that stays (NEWPROJ-074).
                self.wanted.tell(message.clone(), AdditionResult::Succeeded, taking_app);
                CommandDispatcher::run_for(taking_app, self.origin, |origin_app| {
                    self.service.update(origin_app, |service, context| service.take_changed_solution(solution, context));
                    message = self.restore_packages(message.clone(), origin_app);
                });
            }
        });
        Ok(message)
    }

    /// Restores the packages, now that the project is in the solution, and returns what the status bar has said about the addition: `added`, or for a person
    /// also why nothing is restored. The addition has succeeded all the same (NEWPROJ-062).
    fn restore_packages(&mut self, added: String, app: &mut App) -> String {
        let mut refused = None;
        self.restore_refusal = restore_packages_after_change(app, |reason, _| {
            refused = Some(format!("{added} Its packages were not restored, and without them the next build can fail. {reason}"));
        });
        if self.restore_refusal.is_none() || refused.is_some() {
            // While packages are restored the bar beside the text says so, and the text goes on saying what was done (NEWPROJ-067).
            let message = refused.unwrap_or(added);
            self.wanted.tell(message.clone(), AdditionResult::Succeeded, app);
            return message;
        }
        // The text may say by now that Rustide waits for a person, which stays (NEWPROJ-074).
        added
    }

    /// Returns whether the solution is still the one that was open at the beginning.
    pub(crate) fn is_solution_open(&self, app: &App) -> bool {
        self.service.read(app).closing_count() == self.closing_count
    }

    /// Checks what [`Self::is_solution_open`] says.
    ///
    /// # Errors
    ///
    /// Returns that the solution was closed.
    fn check_solution_open(&self, app: &App) -> Result<(), AdditionProblem> {
        let closed = || AdditionProblem::Cancelled(format!("The solution was closed before {} was added.", self.wanted.name()));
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
        open_document(app, &self.wanted.solution).is_some_and(|document| document.is_dirty(app))
            || changed_files(app).iter().any(|path| is_same_path(path, &self.wanted.solution))
    }

    /// Asks whether the unsaved edits of the solution file are saved. From then on everything is done on behalf of whoever counts as answering. The question
    /// goes with the solution (NEWPROJ-075).
    ///
    /// # Errors
    ///
    /// Returns that they are not, that the solution was closed meanwhile, or why nothing can be asked now.
    async fn ask(&mut self, app: &mut AsyncApp) -> Result<(), AdditionProblem> {
        let (sender, answers) = async_channel::bounded(1);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            let origin = (answer == SAVE_AND_CONTINUE.id).then(|| CommandDispatcher::origin(answer_app));
            if sender.try_send(origin).is_err() {
                tracing::debug!("a question about the solution file was answered after nobody waited for it any more");
            }
        };
        let wanted = self.wanted.clone();
        let check = move |_: &'static str, check_app: &mut App| wanted.check_names(&FileAccess::now(check_app));
        let question = self.question();
        let closing_count = self.closing_count;
        let _watching = app
            .update(|ask_app| {
                let id = CommandDispatcher::run_for(ask_app, self.origin, |origin_app| QuestionService::ask_with_check(origin_app, question, check, answered))?;
                Ok(ask_app.observe(&self.service, move |service, watch_app| {
                    if service.read(watch_app).closing_count() != closing_count {
                        QuestionService::withdraw(watch_app, id);
                    }
                }))
            })
            .map_err(|error: QuestionError| AdditionProblem::Failed(format!("{} was not added: {error}", self.wanted.name())))?;
        let answer = answers.recv().await;
        app.update(|check_app| self.check_solution_open(check_app))?;
        let Ok(Some(origin)) = answer else {
            return Err(AdditionProblem::Cancelled(format!("{} was not added to the solution.", self.wanted.name())));
        };
        self.origin = origin;
        Ok(())
    }

    /// Returns the question.
    fn question(&self) -> Question {
        let file = self.wanted.solution.file_name().unwrap_or(self.wanted.solution.as_os_str()).to_string_lossy();
        Question {
            kind: SAVE_SOLUTION_FILE.id,
            origin: self.origin,
            title: "Add Existing Project".into(),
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
        let wanted = self.wanted.clone();
        let purpose = SavePurpose::before(move |check_app| wanted.check_names(&FileAccess::now(check_app)));
        let saving = app.update(|save_app| {
            let document = open_document(save_app, &self.wanted.solution).filter(|document| document.is_dirty(save_app))?;
            Some(CommandDispatcher::run_for(save_app, self.origin, |origin_app| save_documents(vec![document], purpose, origin_app)))
        });
        if let Some(saving) = saving {
            self.origin = saving.await.map_err(problem_of_saving)?.origin;
        }
        let files = [self.wanted.solution.clone()];
        let others = app.update(|save_app| CommandDispatcher::run_for(save_app, self.origin, |origin_app| save_changed_files_only(origin_app, &files)));
        for other in others {
            other.await.map_err(AdditionProblem::Failed)?;
        }
        Ok(())
    }
}

/// Returns what `problem` of saving the solution file means for the project.
fn problem_of_saving(problem: SaveProblem) -> AdditionProblem {
    match problem {
        SaveProblem::Failed(message) => AdditionProblem::Failed(message),
        SaveProblem::Cancelled(message) => AdditionProblem::Cancelled(message),
    }
}
