//! How [`DocumentSearch`] replaces matches (QUICKFIND-020, QUICKFIND-021, QUICKFIND-024): what becomes of the text is worked out in the background, and put in
//! place only when the document is still the same. Otherwise it is worked out again.

use std::{
    ops::Range,
    slice,
    sync::{Arc, atomic::AtomicBool},
};

use gpui::{App, AppContext as _, Context};
use rustide_commands::Guarded;
use rustide_editor::{PreparedChange, TextToChange};
use rustide_text::{ByteOffset, ComparedSide, TextComparison, TextEdit, TextVersion};
use rustide_text_search::{ReplacementText, SearchedParts, TextPattern};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, NewText, SharedSearch, StatusMessage, TextStep, drop_in_background};

use crate::{
    box_look::ReplaceLook,
    document_search::{DocumentSearch, SeenText, not_found, passed_over_message},
    joined_layout::JoinedLayout,
    last_step::{LastStep, LastStepStatus},
    running_search::RunningSearch,
    search_step::{Replacement, ReplacementScope, SearchStep, StepDirection, StepGoal, StepStart},
};

/// A document as it was when a replacement began to be worked out, and what is replaced in it.
struct DocumentToReplace {
    /// The text with everything that follows it.
    document: TextToChange,
    /// The text as the search saw it, with what was selected.
    seen: SeenText,
    /// What is looked for.
    pattern: TextPattern,
    /// What takes its place.
    new_text: ReplacementText,
    /// Which matches are replaced.
    scope: ReplacementScope,
    /// The parts of the text in which they are, or `None` for the whole text.
    parts: Option<SearchedParts>,
}

/// Where an area is after a replacement in it.
struct AreaAfter {
    /// The number of the area.
    number: u64,
    /// Where it is.
    parts: SearchedParts,
}

/// What a replacement comes to.
enum PreparedReplacement {
    /// What becomes of the selection in the text at this version, or `None` when it is no match, or not in the area that is searched.
    Selected {
        /// The version.
        version: TextVersion,
        /// The selection.
        selected: Range<ByteOffset>,
        /// What becomes of it.
        edit: Option<TextEdit>,
        /// Where the area is afterwards, if one is searched.
        parts_after: Option<SearchedParts>,
    },
    /// What becomes of the whole text.
    All {
        /// The change.
        change: Box<PreparedChange>,
        /// How many matches it replaces.
        count: usize,
        /// How many it does not, because something of a removed line is in them.
        passed_over: usize,
        /// Where the area is afterwards, if one is searched.
        parts_after: Option<SearchedParts>,
    },
}

impl DocumentToReplace {
    /// Works out the replacement, off the user interface thread. It returns `None` when `is_stopped` was set meanwhile.
    fn prepare(self, is_stopped: &AtomicBool) -> Option<Result<PreparedReplacement, String>> {
        let Self { document, seen, pattern, new_text, scope, parts } = self;
        let is_of_text = |comparison: &&TextComparison| comparison.text(ComparedSide::Right).version() == document.snapshot().version();
        // The matches are those that the box counts, so they are looked for in both texts when removed lines are shown (COMPARE-053).
        let (layout, text) = seen.comparison().filter(is_of_text).map(JoinedLayout::new).unzip();
        let text = text.unwrap_or_else(|| document.snapshot().to_text());
        let searched = |known: &SearchedParts| layout.as_ref().map_or_else(|| known.clone(), |both| both.parts(known));
        let in_right_text = |edit: TextEdit| match &layout {
            Some(both) => both.edit_of_right(edit),
            None => Some(edit),
        };
        let pattern = match pattern.compile() {
            Ok(compiled) => compiled,
            Err(reason) => return Some(Err(reason)),
        };
        let replacement = new_text.for_pattern(&pattern);
        match scope {
            ReplacementScope::Selected => {
                let place = layout.as_ref().map_or_else(|| seen.selected.clone(), |both| both.selection(&seen));
                let is_inside = parts.as_ref().is_none_or(|known| searched(known).contains(&place));
                let edit = is_inside.then(|| replacement.edit_at(&text, &pattern, &(place.start.get()..place.end.get()))).flatten().and_then(in_right_text);
                let parts_after = parts.zip(edit.as_ref()).map(|(known, made)| known.after_edits(slice::from_ref(made)));
                Some(Ok(PreparedReplacement::Selected { version: document.snapshot().version(), selected: seen.selected, edit, parts_after }))
            }
            ReplacementScope::All => Some(replacement.edits_within(&text, &pattern, parts.as_ref().map(searched).as_ref(), is_stopped)?.and_then(|found| {
                let found_count = found.len();
                let edits: Vec<TextEdit> = found.into_iter().filter_map(in_right_text).collect();
                let count = edits.len();
                let parts_after = parts.map(|known| known.after_edits(&edits));
                let change = document.change(edits).map_err(|error| format!("{error}."))?;
                Ok(PreparedReplacement::All { change: Box::new(change), count, passed_over: found_count.saturating_sub(count), parts_after })
            })),
        }
    }
}

impl DocumentSearch {
    /// Returns what the open box has for replacing, or `None` while it is closed.
    pub(crate) fn replace_look(&self, app: &App) -> Option<ReplaceLook> {
        let open = self.open.as_ref()?;
        let new_text = NewText { text: open.new_text.clone(), ..NewText::chosen_last(app) };
        Some(ReplaceLook { is_shown: open.is_replace_shown, new_text })
    }

    /// Shows the row for the new text in the open box, or takes it away (QUICKFIND-023).
    pub(crate) fn show_replace(&mut self, is_shown: bool, context: &mut Context<'_, Self>) {
        if let Some(open) = &mut self.open {
            open.is_replace_shown = is_shown;
            context.notify();
        }
    }

    /// Makes `text` the new text of the open box.
    pub(crate) fn set_new_text(&mut self, text: String, context: &mut Context<'_, Self>) {
        if let Some(open) = &mut self.open {
            open.new_text = text;
            context.notify();
        }
    }

    /// Begins to work out `replacement`, which `step` is, for the text as it is now. While there is none the step waits.
    pub(crate) fn start_replacement(&mut self, step: &SearchStep, replacement: &Replacement, context: &mut Context<'_, Self>) {
        let document = self.document(context).ok().and_then(|entry| entry.text_to_change(context));
        let Some((document, seen)) = document.zip(self.text_now(context)) else { return };
        let area = self.area_of(step);
        let work = DocumentToReplace {
            document,
            parts: self.parts_of(area, seen.version),
            seen,
            pattern: step.pattern.clone(),
            new_text: replacement.new_text.clone(),
            scope: replacement.scope,
        };
        let is_stopped = Arc::new(AtomicBool::new(false));
        let stops = Arc::clone(&is_stopped);
        let following = context.spawn(async move |search, task_context| {
            let prepared = task_context.background_spawn(async move { work.prepare(&stops) }).await;
            if search.update(task_context, |this, update_context| this.end_replacement(prepared, area, update_context)).is_err() {
                tracing::debug!("a replacement ended after its document was closed");
            }
        });
        self.running = Some(RunningSearch::for_replacement((step.query.unguarded().clone(), area), is_stopped, following));
    }

    /// Puts `prepared` in place, the replacement of the first step in the area with the number `area`, and goes on. When the document has changed since, the
    /// step begins again.
    fn end_replacement(&mut self, prepared: Option<Result<PreparedReplacement, String>>, area: u64, context: &mut Context<'_, Self>) {
        self.running = None;
        let first = self.steps.front().cloned();
        let area_after = |parts_after: Option<SearchedParts>| parts_after.map(|parts| AreaAfter { number: area, parts });
        if let Some(step) = first
            && let Some(replacement) = step.replacement()
            && let Some(outcome) = prepared
        {
            match outcome {
                Ok(PreparedReplacement::Selected { version, selected, edit, parts_after }) => {
                    if self.text_now(context).is_some_and(|now| now.version == version && now.selected == selected) {
                        self.steps.pop_front();
                        self.replace_selected(&step, replacement, (edit, version, area_after(parts_after)), context);
                    }
                }
                Ok(PreparedReplacement::All { change, count, passed_over, parts_after }) => {
                    self.replace_all(&step, replacement, (*change, [count, passed_over], area_after(parts_after)), context);
                }
                Err(reason) => {
                    self.steps.pop_front();
                    refuse(&step, reason.clone(), context);
                    let ended = LastStep { operation: replacement.operation, status: LastStepStatus::NotFound(reason), replacement_count: Some(0) };
                    self.set_last_step(self.guarded(&step.query, ended, context));
                }
            }
        }
        self.go_on(context);
        context.notify();
    }

    /// Makes `edit` of the selected match in the text at `version`, if it is one, after which the area is where `area_after` says, and then goes to the next
    /// match (QUICKFIND-020).
    fn replace_selected(
        &mut self,
        step: &SearchStep,
        replacement: &Replacement,
        (edit, version, area_after): (Option<TextEdit>, TextVersion, Option<AreaAfter>),
        context: &mut Context<'_, Self>,
    ) {
        let Replacement { operation, origin, .. } = *replacement;
        let has_replaced = edit.is_some();
        let start = match edit {
            None => step.start.clone(),
            Some(made) => {
                let replaced = CommandDispatcher::run_for(context, origin, |app| self.put_selected(made, version, app));
                match replaced {
                    Ok(behind) => behind,
                    Err(reason) => {
                        refuse(step, reason.clone(), context);
                        let ended = LastStep { operation, status: LastStepStatus::NotFound(reason), replacement_count: Some(0) };
                        self.set_last_step(self.guarded(&step.query, ended, context));
                        return;
                    }
                }
            }
        };
        if let Some(after) = area_after {
            self.note_replacement_in_area(after.number, &after.parts, context);
        }
        if has_replaced && step.is_of_the_user() {
            NewText::keep_text(context, &replacement.new_text.text);
        }
        // Somebody who has closed the box or looks for something else by now does not want to go to a match of this any more.
        if step.is_of_the_user() && self.box_query().map(Guarded::unguarded) != Some(step.query.unguarded()) {
            let last = self.last_step.take_if(|last| last.unguarded().operation == operation);
            if has_replaced && last.is_some() {
                self.last_step = Some(self.guarded(&step.query, LastStep { operation, status: LastStepStatus::Found, replacement_count: Some(1) }, context));
            }
            return;
        }
        let going_on = LastStep { operation, status: LastStepStatus::Running, replacement_count: Some(usize::from(has_replaced)) };
        self.set_last_step(self.guarded(&step.query, going_on, context));
        let goal = StepGoal::Select { operation, direction: StepDirection::Next, origin, replacement_count: Some(usize::from(has_replaced)) };
        self.steps.push_front(SearchStep::new(goal, (step.query.clone(), step.pattern.clone()), start));
    }

    /// Makes `edit` in the text at `version` for whoever asks now, with the caret behind the new text, and returns that place.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed.
    fn put_selected(&self, edit: TextEdit, version: TextVersion, app: &mut App) -> Result<StepStart, String> {
        let entry = self.document(app)?;
        let surface = entry.text_surface(app)?.ok_or("The document shows no text.")?;
        let end = ByteOffset::new(edit.range.start.get().saturating_add(edit.text.len()));
        entry.change_text(TextStep { name: "Replace Next".into(), version, edits: vec![edit] }, app)?;
        surface.select_range(end..end, app);
        let version_after = entry.text_snapshot(app).ok_or("The document shows no text.")?.version();
        Ok(StepStart::Beside(ComparedSide::Right, end..end, version_after))
    }

    /// Puts `change` in place, which replaces `count` matches and after which the area is where `area_after` says, and says how many it were (QUICKFIND-021),
    /// and that `passed_over` in removed lines were not (COMPARE-053). When the document has changed since, the step stays and begins again.
    fn replace_all(
        &mut self,
        step: &SearchStep,
        replacement: &Replacement,
        (change, [count, passed_over], area_after): (PreparedChange, [usize; 2], Option<AreaAfter>),
        context: &mut Context<'_, Self>,
    ) {
        let Replacement { operation, origin, .. } = *replacement;
        let Ok(entry) = self.document(context) else { return };
        if !entry.takes_change(&change, context) {
            drop_in_background(change, context);
            return;
        }
        self.steps.pop_front();
        let replaced = if count == 0 {
            let passed = passed_over_message(passed_over);
            let reason = passed.map_or_else(|| not_found(step.query.unguarded()), |sentence| format!("Nothing was replaced. {sentence}"));
            if step.is_of_the_user() {
                let message = self.guarded(&step.query, reason.clone(), context);
                SharedSearch::warn(context, message);
            }
            Err(reason)
        } else {
            let put = CommandDispatcher::run_for(context, origin, |app| entry.put_change(change, "Replace All".into(), app));
            put.inspect_err(|reason| refuse(step, reason.clone(), context))
        };
        let (status, replacement_count) = match replaced {
            Ok(_) => (LastStepStatus::Found, count),
            Err(reason) => (LastStepStatus::NotFound(reason), 0),
        };
        if let Some(after) = area_after.filter(|_| replacement_count > 0) {
            self.note_replacement_in_area(after.number, &after.parts, context);
        }
        if replacement_count > 0 && step.is_of_the_user() {
            NewText::keep_text(context, &replacement.new_text.text);
            let replaced_count = if count == 1 { "1 match was replaced.".to_owned() } else { format!("{count} matches were replaced.") };
            let message = match passed_over {
                0 => replaced_count,
                1 => format!("{replaced_count} 1 in removed lines was passed over."),
                _ => format!("{replaced_count} {passed_over} in removed lines were passed over."),
            };
            StatusMessage::set_guarded(context, step.query.with_value(message));
        }
        self.set_last_step(self.guarded(&step.query, LastStep { operation, status, replacement_count: Some(replacement_count) }, context));
    }

    /// Ends `step`, which was taken away and has replaced nothing, for this `reason`.
    pub(crate) fn give_up(&mut self, step: &SearchStep, reason: &str, context: &mut Context<'_, Self>) {
        refuse(step, reason.to_owned(), context);
        if let Some(operation) = step.operation() {
            let ended = LastStep { operation, status: LastStepStatus::NotFound(reason.to_owned()), replacement_count: Some(0) };
            self.set_last_step(self.guarded(&step.query, ended, context));
        }
    }

    /// Returns the document.
    ///
    /// # Errors
    ///
    /// Returns that it is closed, or that the text belongs to no document and cannot be changed.
    pub(crate) fn document(&self, app: &App) -> Result<DocumentEntry, String> {
        self.text.document(self.documents.read(app), app)
    }
}

/// Says `reason` in the status bar, for which nothing was replaced, when `step` is one of the user.
fn refuse(step: &SearchStep, reason: String, app: &mut App) {
    if step.is_of_the_user() {
        StatusMessage::set_guarded(app, step.query.with_value(reason));
    }
}
