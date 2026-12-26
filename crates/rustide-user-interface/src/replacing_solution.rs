//! The [`SolutionReplacement`] type.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use gpui::{App, AsyncApp, Entity, EntityId};
use rustide_commands::CommandOrigin;

use crate::{
    AwaitedAnswer, CommandDispatcher, FileAccess, Question, QuestionItem, SaveProblem, SolutionService,
    closing_solution::ClosingSolution,
    saving_before_closing::{CANCEL, LOSE_CONTENTS, Leaving, SAVE, Unsaved, start_saving},
    solution_service::check_can_open,
};

/// The opening of a solution that is still being made, in the place of the open one, in two steps (NEWPROJ-094):
///
/// 1. [`Self::ask_about_unsaved`] asks what every other opening asks (RECENTSLN-009), before the new solution is made. Save saves. "Don't Save" only remembers
///    what is given up: everything stays open and unsaved, so nobody has lost anything when the new solution cannot be made.
/// 2. [`Self::open`] closes what is open and opens the new solution. It asks again about what was changed since, and about what documents keep nowhere else.
///
/// Both act on behalf of [`Self::origin`], which an answer can change, and end at once when they are dropped, with the question that is open.
#[derive(Debug)]
pub struct SolutionReplacement {
    /// Where the solution is open that is replaced.
    solution: Entity<SolutionService>,
    /// The new solution file, or the folder for it as long as nobody knows its name.
    next: PathBuf,
    /// On whose behalf things go on: whoever wanted it, or the agent that answered a person's question.
    origin: CommandOrigin,
    /// The documents whose unsaved changes are given up, each with the version of its steps then.
    given_up_documents: HashMap<EntityId, u64>,
    /// The other files whose unsaved changes are given up.
    given_up_files: HashSet<PathBuf>,
    /// What documents keep nowhere else and may be lost.
    given_up_contents: Vec<QuestionItem>,
}

impl SolutionReplacement {
    /// Creates the replacement of what is open in `solution` by a solution in `folder`, on behalf of `origin`.
    pub fn new(solution: &Entity<SolutionService>, folder: PathBuf, origin: CommandOrigin) -> Self {
        Self {
            solution: solution.clone(),
            next: folder,
            origin,
            given_up_documents: HashMap::new(),
            given_up_files: HashSet::new(),
            given_up_contents: Vec::new(),
        }
    }

    /// Returns on whose behalf things go on now.
    pub const fn origin(&self) -> CommandOrigin {
        self.origin
    }

    /// Asks whether what is unsaved is saved, until nothing is that nobody has given up, and saves it if that is wanted. Nothing closes.
    ///
    /// # Errors
    ///
    /// Returns that somebody chose Cancel, or why it cannot go on: nothing can be asked now, something cannot be saved, or an agent may not use a document.
    pub async fn ask_about_unsaved(&mut self, app: &mut AsyncApp) -> Result<(), SaveProblem> {
        loop {
            let Some((unsaved, asked)) = self.on_behalf(app, Self::start_asking).map_err(SaveProblem::Failed)? else { return Ok(()) };
            let answer = self.take_answer(asked).await?;
            let saving = self
                .on_behalf(app, |this, answered_app| {
                    let still_unsaved = this.unsaved(&this.leaving(answered_app)?, answered_app);
                    // An answer is about what the question has listed (QUESTION-022).
                    if still_unsaved.paths() != unsaved.paths() {
                        return Ok(None);
                    }
                    still_unsaved.check_access(answered_app)?;
                    if answer == SAVE.id {
                        let purpose = this.closing(answered_app).save_purpose();
                        return Ok(Some(start_saving(still_unsaved, purpose, answered_app)));
                    }
                    this.give_up(&still_unsaved, answered_app);
                    Ok(None)
                })
                .map_err(SaveProblem::Failed)?;
            if let Some(saving) = saving {
                self.origin = saving.await?.origin;
            }
        }
    }

    /// Closes what is open and begins to open the solution file at `path`, once nothing is lost by that which nobody has given up. Before anything is asked,
    /// and again right before anything closes, it is looked up on the disk whether the file can be opened (RECENTSLN-010) and, for an agent, where `path` leads
    /// (RECENTSLN-012).
    ///
    /// # Errors
    ///
    /// Returns that somebody chose Cancel, or why the solution cannot be opened now. What is open stays then.
    pub async fn open(&mut self, path: PathBuf, app: &mut AsyncApp) -> Result<(), SaveProblem> {
        self.next = path;
        loop {
            self.check_next(app).await?;
            self.ask_about_unsaved(app).await?;
            self.ask_about_contents(app).await?;
            // Somebody may have thought about the answers for long, and an answer can have changed on whose behalf this goes on.
            self.check_next(app).await?;
            let has_left = self.on_behalf(app, |this, leaving_app| {
                let leaving = this.leaving(leaving_app)?;
                if !this.unsaved(&leaving, leaving_app).is_empty() || leaving.losses(leaving_app) != this.given_up_contents {
                    return Ok(false);
                }
                this.closing(leaving_app).check_may_go_on(leaving_app)?;
                leaving.leave_at_once(leaving_app)?;
                Ok(true)
            });
            if has_left.map_err(SaveProblem::Failed)? {
                return Ok(());
            }
        }
    }

    /// Looks up on the disk whether the new solution can be opened by whoever is behind this.
    ///
    /// # Errors
    ///
    /// Returns why not.
    async fn check_next(&self, app: &AsyncApp) -> Result<(), SaveProblem> {
        let access = app.update(|access_app| FileAccess::of(access_app, self.origin));
        let next = self.next.clone();
        app.background_executor().spawn(async move { check_can_open(&next, &access) }).await.map_err(SaveProblem::Failed)
    }

    /// Asks whether what documents keep nowhere else may be lost, unless that was answered already (MEMPROF-100).
    ///
    /// # Errors
    ///
    /// Returns that somebody chose Cancel, or why nothing can be asked now.
    async fn ask_about_contents(&mut self, app: &mut AsyncApp) -> Result<(), SaveProblem> {
        let asked = self.on_behalf(app, |this, ask_app| {
            let leaving = this.leaving(ask_app)?;
            let losses = leaving.losses(ask_app);
            if losses.is_empty() || losses == this.given_up_contents {
                this.given_up_contents = losses;
                return Ok(None);
            }
            let asked = this.ask(leaving.question_about_losses(losses.clone()), ask_app)?;
            Ok(Some((losses, asked)))
        });
        let Some((losses, asked)) = asked.map_err(SaveProblem::Failed)? else { return Ok(()) };
        if self.take_answer(asked).await? == LOSE_CONTENTS.id {
            self.given_up_contents = losses;
        }
        Ok(())
    }

    /// Opens the question about what is unsaved and not given up, if there is anything.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be asked, or why an agent cannot go on.
    fn start_asking(&mut self, app: &mut App) -> Result<Option<(Unsaved, AwaitedAnswer)>, String> {
        let leaving = self.leaving(app)?;
        let unsaved = self.unsaved(&leaving, app);
        if unsaved.is_empty() {
            return Ok(None);
        }
        unsaved.check_access(app)?;
        let asked = self.ask(leaving.question_about_unsaved(&unsaved, app), app)?;
        Ok(Some((unsaved, asked)))
    }

    /// Asks `question`, whose answers whoever gives them must be allowed to have the new solution for.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be asked now.
    fn ask(&self, question: Question, app: &mut App) -> Result<AwaitedAnswer, String> {
        let closing = self.closing(app);
        AwaitedAnswer::ask(app, question, move |_, check_app| closing.check_may_go_on(check_app)).map_err(|error| error.to_string())
    }

    /// Waits for the answer of `asked`, and goes on on behalf of whoever counts as giving it.
    ///
    /// # Errors
    ///
    /// Returns that the answer is Cancel.
    async fn take_answer(&mut self, asked: AwaitedAnswer) -> Result<&'static str, SaveProblem> {
        match asked.given().await {
            Some((answer, origin)) if answer != CANCEL.id => {
                self.origin = origin;
                Ok(answer)
            }
            Some(_) | None => Err(SaveProblem::Cancelled("The question about what closes with the solution was answered with Cancel.".to_owned())),
        }
    }

    /// Remembers that the changes of `unsaved` are given up as they are now.
    fn give_up(&mut self, unsaved: &Unsaved, app: &App) {
        self.given_up_documents.extend(unsaved.documents.iter().map(|entry| (entry.view().entity_id(), entry.step_version(app))));
        self.given_up_files.extend(unsaved.files.iter().cloned());
    }

    /// Returns what would be lost by `leaving` and is not given up.
    fn unsaved(&self, leaving: &Leaving, app: &App) -> Unsaved {
        let mut unsaved = leaving.unsaved(app);
        unsaved.documents.retain(|entry| self.given_up_documents.get(&entry.view().entity_id()) != Some(&entry.step_version(app)));
        unsaved.files.retain(|path| !self.given_up_files.contains(path));
        unsaved
    }

    /// Returns what is open now as what the new solution replaces.
    fn closing(&self, app: &App) -> ClosingSolution {
        ClosingSolution::new(&self.solution, Some(self.next.clone()), app)
    }

    /// Returns the leaving of what is open now.
    ///
    /// # Errors
    ///
    /// Returns that there is no document well.
    fn leaving(&self, app: &App) -> Result<Leaving, String> {
        self.closing(app).leaving(app)
    }

    /// Does `work` on behalf of [`Self::origin`].
    fn on_behalf<T>(&mut self, app: &mut AsyncApp, work: impl FnOnce(&mut Self, &mut App) -> T) -> T {
        app.update(|update_app| CommandDispatcher::run_for(update_app, self.origin, |origin_app| work(self, origin_app)))
    }
}
