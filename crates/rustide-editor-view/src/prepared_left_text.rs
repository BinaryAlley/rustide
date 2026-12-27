//! The [`LeftTextPreparation`] type: the step that undoes the last difference of a comparison, worked out before anybody asks for it (COMPARE-110).

use std::time::Duration;

use gpui::{AppContext as _, AsyncApp, Context, Task, WeakEntity};
use rustide_editor::{EditorModel, PreparedChange};
use rustide_text::{ComparedSide, TextVersion, edits_with_lines_of};
use rustide_user_interface::{DocumentVisibility, drop_in_background};

use crate::{ComparisonDocument, compared_editor::ChangeInBoth, comparison_summary::compared_rows};

#[cfg(test)]
#[path = "../tests/unit/prepared_left_text.rs"]
mod tests;

/// How many places have to change for the step to be worth its memory. A smaller one is made at once when it is asked for.
const PLACES_WORTH_PREPARING: usize = 1_000;

/// How long nothing has to change before the step is worked out, so that somebody who edits, or colors that come piece by piece, do not begin it again and
/// again.
const PREPARING_DELAY: Duration = Duration::from_millis(250);

/// The step that was worked out, or none when few places change, with the versions of the left and the right text that it is for.
type WorkedOut = ((TextVersion, TextVersion), Option<Box<ChangeInBoth>>);

/// The step that makes the text at the right that of the left version when one difference is left. All line breaks can change with it (COMPARE-086), which is
/// far too much work for the user interface thread.
#[derive(Default)]
pub(crate) struct LeftTextPreparation {
    /// The step, once it is worked out.
    ready: Option<Box<ChangeInBoth>>,
    /// The versions of the left and the right text between which few places differ, so that nothing is to be prepared.
    small: Option<(TextVersion, TextVersion)>,
    /// What works it out.
    task: Option<Task<()>>,
}

impl ComparisonDocument {
    /// Works out in the background what undoing the last difference changes, when that is much and nobody has done so for the texts as they are now.
    pub(crate) fn prepare_left_text(&mut self, context: &mut Context<'_, Self>) {
        if self.left_text.task.is_some() || !self.has_much_to_prepare(context) || self.has_prepared_left_text(context) {
            return;
        }
        let executor = context.background_executor().clone();
        self.left_text.task = Some(context.spawn(async move |view: WeakEntity<Self>, task_context: &mut AsyncApp| {
            executor.timer(PREPARING_DELAY).await;
            let begun = view.update(task_context, |this, begin_context| this.begin_preparing(begin_context));
            let Ok(Some(working)) = begun else {
                let ended = view.update(task_context, |this, _| this.left_text.task = None);
                tracing::trace!(is_open = ended.is_ok(), "there is no step to prepare any more");
                return;
            };
            let (versions, prepared) = working.await;
            let taken = view.update(task_context, |this, update_context| {
                this.left_text.task = None;
                this.left_text.small = prepared.is_none().then_some(versions);
                drop_in_background(this.left_text.ready.take(), update_context);
                this.left_text.ready = prepared;
                // Something can have been found out about the texts meanwhile.
                this.prepare_left_text(update_context);
            });
            tracing::trace!(is_open = taken.is_ok(), "the step that undoes the last difference was looked at");
        }));
    }

    /// Forgets the step, because a text has changed or nobody sees the comparison.
    pub(crate) fn forget_left_text(&mut self, context: &mut Context<'_, Self>) {
        self.left_text.task = None;
        self.left_text.small = None;
        if let Some(outdated) = self.left_text.ready.take() {
            drop_in_background(outdated, context);
        }
    }

    /// Takes the step out that makes the text at `right` into the one at `left`, when it was worked out and still fits both the document and the editor.
    pub(crate) fn take_prepared_left_text(&mut self, (left, right): (TextVersion, TextVersion), context: &mut Context<'_, Self>) -> Option<ChangeInBoth> {
        let is_of_these = self.compared.is_some_and(|(known_left, known_right, _)| (known_left, known_right) == (left, right));
        if is_of_these && self.has_prepared_left_text(context) {
            return self.left_text.ready.take().map(|ready| *ready);
        }
        None
    }

    /// Returns whether one difference is left, in a text on the screen with so many lines that very many places can change with it.
    fn has_much_to_prepare(&self, context: &Context<'_, Self>) -> bool {
        let right = self.editor(ComparedSide::Right).read(context);
        let is_seen = self.has_document() && !self.is_comparing() && !self.is_left_text_new && right.visibility() == DocumentVisibility::Shown;
        let is_small = |known: (TextVersion, TextVersion)| self.compared.is_some_and(|(left_now, right_now, _)| (left_now, right_now) == known);
        is_seen
            && !self.left_text.small.is_some_and(is_small)
            && compared_rows(right).is_some_and(|rows| {
                let comparison = rows.comparison();
                comparison.difference_count() == 1 && comparison.text(ComparedSide::Right).line_count() >= PLACES_WORTH_PREPARING
            })
    }

    /// Returns whether the step is worked out for the texts and all that is known of them now.
    fn has_prepared_left_text(&self, context: &Context<'_, Self>) -> bool {
        let (document, right) = (self.document().read(context), self.editor(ComparedSide::Right).read(context));
        self.left_text.ready.as_ref().is_some_and(|ready| {
            document.model().is_some_and(|model| model.is_newest(&ready.in_document)) && right.model().is_some_and(|model| model.is_newest(&ready.in_view))
        })
    }

    /// Begins to work the step out from the texts as they are now, and returns what does it, with the versions of the texts. It gives no step when only few
    /// places change. Returns `None` when there is nothing to work out.
    fn begin_preparing(&self, context: &mut Context<'_, Self>) -> Option<Task<WorkedOut>> {
        if !self.has_much_to_prepare(context) || self.has_prepared_left_text(context) {
            return None;
        }
        let right_editor = self.editor(ComparedSide::Right).read(context);
        let comparison = compared_rows(right_editor)?.comparison().clone();
        let in_view = right_editor.model().map(EditorModel::text_to_change)?;
        let in_document = self.document().read(context).model().map(EditorModel::text_to_change)?;
        let (left, right) = (comparison.text(ComparedSide::Left).clone(), comparison.text(ComparedSide::Right).clone());
        let is_same = right_editor.has_text_of(self.document(), context) && in_view.snapshot().version() == right.version();
        let difference = comparison.difference(0).filter(|_| is_same)?;
        Some(context.background_spawn(async move {
            let versions = (left.version(), right.version());
            let edits = edits_with_lines_of(&right, difference.right_lines, &left, difference.left_lines);
            if edits.len() < PLACES_WORTH_PREPARING {
                return (versions, None);
            }
            let worked_out = in_document.change(edits.clone()).and_then(|in_document| {
                let in_view = in_view.change(edits).map(PreparedChange::without_way_back)?;
                Ok(Box::new(ChangeInBoth { in_document, in_view }))
            });
            if let Err(error) = &worked_out {
                tracing::warn!(%error, "the step that undoes the last difference could not be worked out");
            }
            (versions, worked_out.ok())
        }))
    }
}
