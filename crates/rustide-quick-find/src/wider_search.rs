//! How Quick Find searches the places that are wider than the document: it runs the commands of Find in Files, and takes the box along to the document of the
//! match (QUICKFIND-035).

use gpui::{App, Context, Entity};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, Guarded};
use rustide_text_search::{SearchOption, TextQuery};
use rustide_user_interface::{CommandDispatcher, FileSearchEnd, FileSearchOutcome, FileSearches, NewText, SharedSearch};

use crate::{
    box_place::{BoxPlace, FIND_ALL_IN_FILES},
    document_search::{DocumentSearch, not_found},
    file_operation::{FileGoal, FileOperation, FocusPlace},
    find_commands::is_for_an_agent,
    last_step::{LastStep, LastStepStatus},
    ongoing_work::BoxUsed,
    quick_find::QuickFind,
    search_step::StepDirection,
};

/// The command of Find in Files that goes to the next match.
const FIND_NEXT_IN_FILES: CommandId = CommandId::new("find-in-files.find-next");
/// The command of Find in Files that goes to the previous match.
const FIND_PREVIOUS_IN_FILES: CommandId = CommandId::new("find-in-files.find-previous");
/// The command of Find in Files that replaces the selected match and goes to the next one.
const REPLACE_NEXT_IN_FILES: CommandId = CommandId::new("find-in-files.replace-next");
/// The command of Find in Files that replaces every match.
const REPLACE_ALL_IN_FILES: CommandId = CommandId::new("find-in-files.replace-all");
/// The command of Find in Files that ends what it does.
pub(crate) const STOP_IN_FILES: CommandId = CommandId::new("find-in-files.stop");

/// Goes to the match of `query` in `place` that `direction` leads to, for the box of `search`, and returns the number of the step.
///
/// # Errors
///
/// Returns why nothing was started.
pub(crate) fn find_in_place(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    direction: StepDirection,
    (query, place): (Guarded<TextQuery>, BoxPlace),
    app: &mut App,
) -> Result<u64, String> {
    let command = match direction {
        StepDirection::Next => FIND_NEXT_IN_FILES,
        StepDirection::Previous => FIND_PREVIOUS_IN_FILES,
    };
    let focus = search.read(app).focus_place(app);
    let arguments = step_arguments(search, (&query, place), focus, app);
    let goal = |step| FileGoal::GoTo { step, focus, is_replacement: false };
    start_step(quick_find, search, (command, &arguments), ((query, place), goal), app)
}

/// Replaces the selected match of `query` by `new_text` and goes to the next one in `place`, for the box of `search`, and returns the number of the step.
///
/// # Errors
///
/// Returns why nothing was started.
pub(crate) fn replace_next_in_place(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    new_text: &NewText,
    (query, place): (Guarded<TextQuery>, BoxPlace),
    app: &mut App,
) -> Result<u64, String> {
    let focus = search.read(app).focus_place(app);
    let arguments = with_new_text(step_arguments(search, (&query, place), focus, app), new_text);
    let goal = |step| FileGoal::GoTo { step, focus, is_replacement: true };
    start_step(quick_find, search, (REPLACE_NEXT_IN_FILES, &arguments), ((query, place), goal), app)
}

/// Replaces every match of `query` in `place` by `new_text`, for the box of `search`, and returns the number of the step.
///
/// # Errors
///
/// Returns why nothing was started.
pub(crate) fn replace_all_in_place(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    new_text: &NewText,
    (query, place): (Guarded<TextQuery>, BoxPlace),
    app: &mut App,
) -> Result<u64, String> {
    let arguments = with_new_text(search_arguments(&query, place), new_text);
    start_step(quick_find, search, (REPLACE_ALL_IN_FILES, &arguments), ((query, place), |step| FileGoal::Replace { step }), app)
}

/// Lists every match of `query` in `place` in the results of Find in Files (QUICKFIND-017), for the box of `search`, of which it lists only the area when that
/// is the place, and returns the number of that operation if there is one.
///
/// # Errors
///
/// Returns why nothing was started.
pub(crate) fn list_in_place(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    (query, place): (Guarded<TextQuery>, BoxPlace),
    app: &mut App,
) -> Result<Option<u64>, String> {
    let known = search.read(app);
    let parts = known.area().filter(|_| known.place() == Some(place)).map(|area| area.parts().cloned().ok_or("The block at the caret is not known yet."));
    let arguments = match parts.transpose()? {
        // Nothing is left of it, which is no text that names parts.
        Some(gone) if gone.is_empty() => {
            let reason = known.guarded(&query, not_found(query.unguarded()), app);
            return Err(CommandDispatcher::reason_for(app, reason));
        }
        Some(searched) => {
            let of_document = search_arguments(&query, BoxPlace::CurrentDocument);
            of_document.with("searchedParts", searched.to_string()).with("partLabel", known.place_label(place, app).to_string())
        }
        None if place == BoxPlace::CurrentWindow => search_arguments(&query, BoxPlace::CurrentDocument),
        None => search_arguments(&query, place),
    };
    let arguments = match known.text.tool_window().filter(|_| !place.is_wider()) {
        Some(id) => arguments.with("toolWindow", id.as_str()),
        None => arguments,
    };
    let operation = run_in_files(FIND_ALL_IN_FILES, &arguments, app)?;
    if let Some(started) = operation.filter(|_| !is_for_an_agent(app)) {
        let text = search.read(app).text.clone();
        quick_find.update(app, |this, _| this.file_operations.push(FileOperation { operation: started, text, query, place, goal: FileGoal::List }));
        QuickFind::tell_whether_in_files(quick_find, search, app);
    }
    Ok(operation)
}

/// Ends the steps from file to file whose box is closed or looks for something else by now. It does that after the current update, when every box knows what it
/// looks for. A replacement of all matches goes on (QUICKFIND-024).
pub(crate) fn stop_outdated_steps(quick_find: &Entity<QuickFind>, app: &mut App) {
    let stopped = quick_find.clone();
    app.defer(move |deferred_app| {
        for operation in stopped.read(deferred_app).outdated_steps(deferred_app) {
            let outcome = CommandDispatcher::run(STOP_IN_FILES, &CommandArguments::default().with("operation", operation.to_string()), deferred_app);
            tracing::debug!(operation, ?outcome, "a step of Quick Find was stopped");
        }
    });
}

/// Takes note that a search in files has ended. When it is one of Quick Find, the box goes along to the document of the match, or says that there is none.
pub(crate) fn follow_end(quick_find: &Entity<QuickFind>, end: FileSearchEnd<'_>, app: &mut App) {
    let Some((ended, search)) = quick_find.update(app, |this, _| this.take_file_operation(end.operation)) else { return };
    let is_wanted = search.read(app).looks_for(&ended.query, ended.place);
    let status = match end.outcome {
        FileSearchOutcome::WentTo(_) | FileSearchOutcome::Listed(_) => Some(LastStepStatus::Found),
        FileSearchOutcome::NotFound if end.is_end_of_round => Some(LastStepStatus::NotFound(FileSearches::NO_MORE_MATCHES.to_owned())),
        FileSearchOutcome::NotFound => Some(LastStepStatus::NotFound(not_found(ended.query.unguarded()))),
        FileSearchOutcome::Stopped => None,
    };
    let replacement_count = match (ended.goal, end.outcome) {
        (FileGoal::Replace { .. }, FileSearchOutcome::Listed(count)) => Some(count),
        (FileGoal::Replace { .. }, FileSearchOutcome::WentTo(_) | FileSearchOutcome::NotFound | FileSearchOutcome::Stopped) => Some(0),
        (FileGoal::GoTo { .. } | FileGoal::List, _) => None,
    };
    QuickFind::tell_whether_in_files(quick_find, &search, app);
    search.update(app, |this, context| {
        if let Some(operation) = ended.step() {
            let step = status.map(|known| ended.query.with_value(LastStep { operation, status: known, replacement_count }));
            this.end_file_step(operation, step, context);
        }
        if is_wanted && ended.place.is_wider() && end.outcome == FileSearchOutcome::NotFound && !end.is_end_of_round {
            this.note_found_nowhere(context);
        }
    });
    if let (true, FileSearchOutcome::WentTo(_), FileGoal::GoTo { focus, is_replacement, .. }) = (is_wanted, end.outcome, ended.goal)
        && let Err(reason) = take_box_along(quick_find, &search, (focus, is_replacement), app)
    {
        tracing::debug!(reason, "the box of Quick Find stayed in its document");
    }
}

/// Moves the box of `left` to the active document, where the match is, with the focus if that was in the box. A box that is open there takes over the text and
/// the place, and after Replace Next what it needs for the next one.
///
/// # Errors
///
/// Returns why the active document can have no box.
fn take_box_along(
    quick_find: &Entity<QuickFind>,
    left: &Entity<DocumentSearch>,
    (focus, is_replacement): (FocusPlace, bool),
    app: &mut App,
) -> Result<(), String> {
    let reached = QuickFind::search_active_document(quick_find, app)?;
    if reached == *left {
        return Ok(());
    }
    let search = left.read(app);
    let (Some(query), Some(place), Some(replace)) = (search.box_query().cloned(), search.place(), search.replace_look(app)) else { return Ok(()) };
    let last_step = left.update(app, |this, context| {
        this.close(false, context);
        this.last_step.take()
    });
    reached.update(app, |this, context| {
        let was_open = this.box_query().is_some();
        this.open(query, None, false, context);
        this.set_place(place, context);
        if !was_open || is_replacement {
            this.show_replace(replace.is_shown, context);
            this.set_new_text(replace.new_text.text, context);
        }
        this.last_step = last_step;
        this.focus_box(focus, context);
    });
    Ok(())
}

/// Starts `command` of Find in Files with its arguments, as a step of `search` that looks for a query in a place, with the goal that is made of the number of
/// the step, which is returned.
///
/// # Errors
///
/// Returns why nothing was started.
fn start_step(
    quick_find: &Entity<QuickFind>,
    search: &Entity<DocumentSearch>,
    (command, arguments): (CommandId, &CommandArguments),
    ((query, place), goal): ((Guarded<TextQuery>, BoxPlace), impl FnOnce(u64) -> FileGoal),
    app: &mut App,
) -> Result<u64, String> {
    let operation = run_in_files(command, arguments, app)?.ok_or("Find in Files did not start.")?;
    let text = search.read(app).text.clone();
    let of_query = query.with_value(());
    let (step, made) = quick_find.update(app, |this, _| {
        let step = this.next_operation();
        let made = goal(step);
        this.file_operations.push(FileOperation { operation, text, query, place, goal: made });
        (step, made)
    });
    let replacement_count = matches!(made, FileGoal::Replace { .. }).then_some(0);
    QuickFind::tell_whether_in_files(quick_find, search, app);
    let begun = of_query.with_value(LastStep { operation: step, status: LastStepStatus::Running, replacement_count });
    search.update(app, |this, context| this.begin_file_step(begun, context));
    Ok(step)
}

/// Runs `command` of Find in Files with `arguments`, and returns the number of the operation if it started one.
///
/// # Errors
///
/// Returns why it did not run.
fn run_in_files(command: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    match CommandDispatcher::run(command, arguments, app) {
        CommandOutcome::Started { operation } => Ok(Some(operation)),
        CommandOutcome::Completed | CommandOutcome::Asked { .. } => Ok(None),
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err("Find in Files is not there.".to_owned()),
    }
}

/// Returns the arguments with which Find in Files looks for `query` in `place`, and leaves alone what the user has in its window. The text goes on as guarded
/// as it is.
fn search_arguments(query: &Guarded<TextQuery>, place: BoxPlace) -> CommandArguments {
    let named = CommandArguments::default().with_guarded("text", query.clone().map(|known| known.text)).with("lookIn", place.name()).with("isApart", "true");
    SearchOption::ALL.into_iter().fold(named, |given, option| given.with(option.name(), query.unguarded().is_on(option).to_string()))
}

/// Returns the same for a step that begins where the box of `search` does, while the focus is at `focus`. It belongs to a round that ends, and it goes from
/// text to text with the step, stays in a tool window, and goes from box to box with [`take_box_along`].
fn step_arguments(search: &Entity<DocumentSearch>, (query, place): (&Guarded<TextQuery>, BoxPlace), focus: FocusPlace, app: &App) -> CommandArguments {
    let arguments = search_arguments(query, place).with("moveFocus", (focus == FocusPlace::Document).to_string()).with("goesInRounds", "true");
    let known = search.read(app);
    // From a tool window the steps begin at the caret of the active document.
    match known.box_start().filter(|_| known.text.path().is_some()) {
        Some(start) => arguments.with("startAt", start.get().to_string()),
        None => arguments,
    }
}

/// Returns `arguments` with `new_text` in them.
fn with_new_text(arguments: CommandArguments, new_text: &NewText) -> CommandArguments {
    arguments.with("newText", new_text.text.clone()).with("preserveCase", new_text.should_preserve_case.to_string())
}

impl QuickFind {
    /// Takes the operation that Find in Files calls `operation` out of those that run, with the search whose box it belongs to. It is `None` when it is none of
    /// Quick Find, or when the document was closed.
    fn take_file_operation(&mut self, operation: u64) -> Option<(FileOperation, Entity<DocumentSearch>)> {
        let index = self.file_operations.iter().position(|running| running.operation == operation)?;
        let taken = self.file_operations.swap_remove(index);
        let search = self.search_in(&taken.text)?;
        Some((taken, search))
    }

    /// Returns the numbers of the steps that nobody waits for any more: the box is closed, or it looks for something else or somewhere else.
    fn outdated_steps(&self, app: &App) -> Vec<u64> {
        let is_wanted = |running: &FileOperation| self.search_in(&running.text).is_some_and(|search| search.read(app).looks_for(&running.query, running.place));
        let steps = self.file_operations.iter().filter(|running| matches!(running.goal, FileGoal::GoTo { .. }));
        steps.filter(|running| !is_wanted(running)).map(|running| running.operation).collect()
    }
}

impl DocumentSearch {
    /// Makes `step`, which runs in files, the last one.
    fn begin_file_step(&mut self, step: Guarded<LastStep>, context: &mut Context<'_, Self>) {
        SharedSearch::take_message_back(context);
        self.last_step = Some(step);
        context.emit(BoxUsed);
        context.notify();
    }

    /// Makes `ended` what became of the step `operation`, or forgets the step when it was stopped. It changes nothing when there was another step since.
    fn end_file_step(&mut self, operation: u64, ended: Option<Guarded<LastStep>>, context: &mut Context<'_, Self>) {
        if self.last_step.as_ref().is_some_and(|last| last.unguarded().operation == operation) {
            self.last_step = ended;
            context.notify();
        }
    }
}
