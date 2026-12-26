//! The summary of a comparison, which shows only what differs with a few equal lines around it (COMPARE-055).

use gpui::{App, Context};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_editor::{ComparedRows, EditorModel};
use rustide_text::{ComparedSide, ComparisonSummary};

use crate::{
    ComparisonDocument, EditorView,
    comparison_document::enable_in_comparison,
    comparison_moving::{in_comparison, register},
};

/// Shows only what differs, or all lines again.
pub(crate) const TOGGLE_SUMMARY: CommandId = CommandId::new("comparison.toggle-summary");

/// The icon of [`TOGGLE_SUMMARY`], a page with a plus and a minus (COMPARE-020).
pub(crate) const SUMMARY_ICON: &str = "comparison-summary";

/// Which lines of the texts a comparison shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ShownLines {
    /// Every line.
    #[default]
    All,
    /// Those that differ, with a few equal ones around them.
    Differing,
}

impl ComparisonDocument {
    /// Shows only what differs, or all lines again. The row that has the caret or is at the top stays where it is, and nothing that was opened before is
    /// known any more.
    fn toggle_summary(&mut self, context: &mut Context<'_, Self>) {
        self.shown_lines = match self.shown_lines {
            ShownLines::All => ShownLines::Differing,
            ShownLines::Differing => ShownLines::All,
        };
        self.arrange_rows(context);
        self.bring_together(self.keyboard_side(), context);
        context.notify();
    }

    /// Returns what the summary folds while there is one, with what is open in `known`, the rows of an earlier comparison of the same left text.
    pub(crate) fn summary_of(&self, rows: &ComparedRows, known: Option<&ComparedRows>) -> Option<ComparisonSummary> {
        let opened = known.and_then(ComparedRows::summary);
        (self.shown_lines == ShownLines::Differing).then(|| opened.map_or_default(|summary| summary.for_comparison(rows.comparison())))
    }

    /// Shows in the other text the lines too that were opened in the one on `side`: both have the same ones folded.
    pub(crate) fn follow_opened_lines(&self, side: ComparedSide, context: &mut Context<'_, Self>) {
        let [own, other] = [side, side.other()].map(|each| compared_rows(self.editor(each).read(context)).cloned());
        let Some((opened, rows)) = own.as_ref().and_then(ComparedRows::summary).zip(other) else { return };
        if rows.summary().is_none_or(|summary| summary.has_same_open(opened)) {
            return;
        }
        let summary = opened.for_comparison(rows.comparison());
        self.editor(side.other()).clone().update(context, |view, editor_context| view.place_beside(rows.with_summary(Some(summary)), editor_context));
    }
}

/// Returns how the rows of `view` are placed beside those of the other text, once the texts were compared.
pub(crate) fn compared_rows(view: &EditorView) -> Option<&ComparedRows> {
    view.model()?.outlining().display_map().compared_rows()
}

/// Shows the lines around the caret of `model` when it is in one that the summary of a comparison folds. At the start of the row for them it stays there.
pub(crate) fn show_folded_caret(model: &mut EditorModel) {
    let (snapshot, head) = (model.snapshot(), model.selection().head);
    let line = snapshot.line_of(head);
    if model.outlining().display_map().folded_at(line).is_some_and(|folded| snapshot.line_start(folded.first) != Some(head)) {
        model.show_folded_lines(line);
    }
}

/// Registers the command that switches the summary on and off.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_summary(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(TOGGLE_SUMMARY, "Summary").with_shortcut("Ctrl+\\, Ctrl+5").with_icon(SUMMARY_ICON);
    register(app, in_comparison(command), |view, _, context| {
        view.toggle_summary(context);
        Ok(())
    })?;
    enable_in_comparison(app, TOGGLE_SUMMARY, |_, _| true);
    Ok(())
}
