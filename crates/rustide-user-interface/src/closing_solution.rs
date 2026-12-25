//! Closing the solution with its documents, and opening another one in its place (RECENTSLN-008 to RECENTSLN-012).

use std::path::PathBuf;

use gpui::{App, Entity};
use rustide_commands::CommandOrigin;
use rustide_workspace::EvaluationWork;

use crate::{
    AgentPermissions, CommandDispatcher, DocumentWell, Evaluations, FileAccess, OPEN_SOLUTIONS, SolutionDocuments, SolutionService, check_no_program_is_debugged,
    main_document_well, permission_refusal, saving_before_closing::Leaving, saving_documents::SavePurpose,
};

/// The solution that is to close, with what follows. The documents close with it, also those that are open without a solution.
#[derive(Debug, Clone)]
pub(crate) struct ClosingSolution {
    /// Where it is open.
    solution: Entity<SolutionService>,
    /// What [`SolutionService::closing_count`] was when somebody wanted to close it.
    closing_count: u64,
    /// The solution that is opened in its place, if any.
    next: Option<PathBuf>,
}

/// Closes the solution and all documents when nothing is unsaved; otherwise asks first whether to save it, documents and changed solution and project files in
/// one question (RECENTSLN-009, BUILDCONFIG-052, EDITOR-121).
///
/// # Errors
///
/// Returns why nothing happened: a question is open, or an agent may not use a document with unsaved changes.
pub(crate) fn close_solution_or_ask(solution: &Entity<SolutionService>, app: &mut App) -> Result<(), String> {
    ClosingSolution::new(solution, None, app).leaving(app)?.leave_or_ask(app)
}

/// Opens the solution at `path`, unless it is closed to the agent that wants it (GITBASE-098, MCPOPTIONS-054). When a solution or a document is open, Rustide
/// first looks in the background whether the other one can be opened, and then closes them as [`close_solution_or_ask`] does (RECENTSLN-010). A dialog or a
/// look at the disk can come before this, so a debugging session that began meanwhile is noticed here (DEBUGRUN-080).
///
/// # Errors
///
/// Returns why nothing happens: an agent may not open it or may not use a document with unsaved changes, a program is being debugged, or something is unsaved
/// while another question is open.
pub(crate) fn open_solution_at(solution: &Entity<SolutionService>, path: PathBuf, app: &mut App) -> Result<(), String> {
    check_no_program_is_debugged(app)?;
    FileAccess::now(app).check(&path, None)?;
    let closing = ClosingSolution::new(solution, Some(path.clone()), app);
    let leaving = closing.leaving(app)?;
    let service = solution.read(app);
    if service.session().is_none() && !service.is_loading() && !leaving.has_files(app) {
        solution.update(app, |opened, context| opened.open(path, context));
        return Ok(());
    }
    leaving.check_can_go_on(app)?;
    solution.update(app, |looking, context| looking.look_before_opening(path, |found_app| leaving.leave_or_show_why_not(found_app), context));
    Ok(())
}

/// Opens the solution at `path` beside the documents that are open, as at the start of Rustide: nothing is asked, and every document stays open with its
/// changes (RECENTSLN-008, SOLSTATE-029). This is for a solution that comes back with recovered documents (RECOVER-042), where none is open. When there is one
/// by now, nothing happens, since only a question could take it away.
///
/// # Errors
///
/// Returns why nothing happens: a program is being debugged, or an agent may not open it.
pub(crate) fn open_solution_beside_documents(solution: &Entity<SolutionService>, path: PathBuf, app: &mut App) -> Result<(), String> {
    check_no_program_is_debugged(app)?;
    FileAccess::now(app).check(&path, None)?;
    let service = solution.read(app);
    if service.session().is_none() && !service.is_loading() {
        solution.update(app, |opened, context| opened.open(path, context));
    }
    Ok(())
}

impl ClosingSolution {
    /// Names what is open in `solution` now as what is to close before `next` is opened, if there is a next one.
    fn new(solution: &Entity<SolutionService>, next: Option<PathBuf>, app: &App) -> Self {
        Self { solution: solution.clone(), closing_count: solution.read(app).closing_count(), next }
    }

    /// Returns the leaving of this solution, for whoever wants it now.
    ///
    /// # Errors
    ///
    /// Returns that there is no document well.
    fn leaving(self, app: &App) -> Result<Leaving, String> {
        let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
        Ok(Leaving::of_solution(documents, self, app))
    }

    /// Returns whether it is still the one that is open. What somebody answers about another one is about nothing any more.
    pub(crate) fn is_still_open(&self, app: &App) -> bool {
        self.solution.read(app).closing_count() == self.closing_count
    }

    /// Checks that whoever things happen for now may have what follows. Opening a solution can run commands, so an agent that lets it go on needs what it needs
    /// for opening it itself, whoever wanted it (RECENTSLN-012, QUESTION-062). Closing needs nothing more here: the answers say what they need.
    ///
    /// # Errors
    ///
    /// Returns the sentence for the agent that may not.
    pub(crate) fn check_may_go_on(&self, app: &App) -> Result<(), String> {
        let Some(path) = &self.next else { return Ok(()) };
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) && !AgentPermissions::is_on(app, &OPEN_SOLUTIONS) {
            return Err(permission_refusal(&OPEN_SOLUTIONS));
        }
        FileAccess::now(app).check(path, None)
    }

    /// Returns what documents are saved for before this closes.
    pub(crate) fn save_purpose(&self) -> SavePurpose {
        let closing = self.clone();
        SavePurpose::before(move |app| closing.check_may_go_on(app))
    }

    /// Looks up on the disk, before anything closes, whether an agent that lets this go on may use the next solution, and returns whether it does
    /// (RECENTSLN-012). When the agent may, `go_on` runs on its behalf; otherwise the status bar says why not. A person may use every file, so then nothing is
    /// looked up.
    pub(crate) fn look_first(&self, go_on: impl FnOnce(&mut App) + 'static, app: &mut App) -> bool {
        let Some(path) = self.next.clone().filter(|_| !FileAccess::now(app).is_unrestricted()) else { return false };
        self.solution.update(app, |service, context| service.look_before_opening(path, go_on, context));
        true
    }

    /// Remembers what is open in `documents`, closes it with the solution, and begins to open the next one (RECENTSLN-010), which whoever this happens for may
    /// use, as [`Self::look_first`] has found out.
    ///
    /// # Errors
    ///
    /// Returns what keeps the solution when another one is to take its place: a debugging session has begun meanwhile (DEBUGRUN-080), or the projects of the
    /// other one may not be evaluated for whoever this happens for (MCPOPTIONS-066).
    pub(crate) fn leave(&self, documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
        let mut next = None;
        if let Some(path) = &self.next {
            check_no_program_is_debugged(app)?;
            // Before anything closes, and not sooner: for a person this accepts what agents have written.
            next = Some((path.clone(), Evaluations::clear(app, EvaluationWork::Load)?));
        }
        SolutionDocuments::solution_closes(app);
        documents.update(app, DocumentWell::close_files);
        self.solution.update(app, |service, context| match next {
            Some((path, clearance)) => service.open_checked(path, clearance, context),
            None => service.close(context),
        });
        Ok(())
    }
}
