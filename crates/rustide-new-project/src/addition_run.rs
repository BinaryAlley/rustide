//! The [`AdditionRun`] type.

use std::slice;

use gpui::{App, AsyncApp};
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, FileAccess, OpenSolutionSaves, WaitingAccess, follow_changed_files, main_document_well, restore_packages_after_change,
};

use crate::{
    addition_log::AdditionResult,
    error::AdditionProblem,
    open_solution_work::{NEEDS, OpenSolutionWork},
    wanted_project::WantedProject,
};

/// The adding of one project from its beginning to its end.
#[derive(Debug)]
pub(crate) struct AdditionRun {
    /// The project.
    pub wanted: WantedProject,
    /// The solution that gets it, and on whose behalf.
    pub work: OpenSolutionWork,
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
        let (access, detection) = app.update(|access_app| (FileAccess::of(access_app, self.work.origin), OpenSolutionSaves::now(access_app).detection()));
        let wanted = self.wanted.clone();
        let added = app.background_executor().spawn(async move { wanted.examine(&access, detection) }).await?;
        self.work.save_unsaved(app).await?;
        // Rustide waits for the file when it exits, as for one that is saved. What an agent writes is noted as the agent's (NEWPROJ-069).
        let ((access_now, following), saves, under_way) = app.update(|write_app| {
            let under_way = DocumentEntry::saves(write_app).begin();
            CommandDispatcher::run_for(write_app, self.work.origin, |origin_app| {
                (WaitingAccess::follow_with(origin_app, NEEDS), OpenSolutionSaves::now(origin_app), under_way)
            })
        });
        let written = self.wanted.clone();
        let solution = app.background_executor().spawn(async move { written.write(added, &access_now, &saves) }).await?;
        drop((following, under_way));
        let mut message = format!("{} was added to the solution.", self.wanted.name());
        app.update(|taking_app| {
            if let Some(documents) = main_document_well(taking_app) {
                // A tab with the solution file shows what is in it now (FILEOP-094).
                follow_changed_files(&documents, slice::from_ref(&self.wanted.solution), taking_app);
            }
            if self.work.is_solution_open(taking_app) {
                // Before the solution is told: when it has to wait for a person, it says so, and that stays (NEWPROJ-074).
                self.wanted.tell(message.clone(), AdditionResult::Succeeded, taking_app);
                CommandDispatcher::run_for(taking_app, self.work.origin, |origin_app| {
                    self.work.service.update(origin_app, |service, context| service.take_changed_solution(solution, context));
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
}
