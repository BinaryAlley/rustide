//! The [`TextInUse`] type.

use std::{ops::Range, path::PathBuf};

use gpui::{App, Entity, WeakEntity};
use rustide_editor::EditorModel;
use rustide_text::{ByteOffset, ComparedSide, LineIndex, TextComparison, TextDifference, TextSnapshot};
use rustide_user_interface::{DocumentEntry, FileAccess, TextStep, active_document};

use crate::{
    ComparisonDocument, EditorView, ReadyText, active_comparison,
    chosen_difference::{edits_with_left_lines, selected_lines_of, write_with_left_lines},
};

/// The text that has the keyboard in the active tab: that of a file, or one side of a comparison, also of one between the lines of a document. The rows that
/// features give the editor's context menu are about it (EDCTX-011, COMPARE-107).
///
/// A feature asks for it each time its rows are read or its command runs, and keeps it no longer than that, unless it checks afterwards that
/// [`Self::snapshot`] is still the same text. Whoever waits meanwhile keeps a [`WeakTextInUse`], so that the text can be closed.
#[derive(Debug, Clone)]
pub struct TextInUse {
    /// The editor that shows the text.
    editor: Entity<EditorView>,
    /// The comparison that the editor is a side of, with that side.
    comparison: Option<(Entity<ComparisonDocument>, ComparedSide)>,
}

/// A [`TextInUse`] that does not keep the text open.
#[derive(Debug, Clone)]
pub struct WeakTextInUse {
    /// The editor that shows the text.
    editor: WeakEntity<EditorView>,
    /// The comparison that the editor is a side of, with that side.
    comparison: Option<(WeakEntity<ComparisonDocument>, ComparedSide)>,
}

impl WeakTextInUse {
    /// Returns the text, or `None` when it was closed meanwhile.
    pub fn upgrade(&self) -> Option<TextInUse> {
        let comparison = match &self.comparison {
            Some((comparison, side)) => Some((comparison.upgrade()?, *side)),
            None => None,
        };
        Some(TextInUse { editor: self.editor.upgrade()?, comparison })
    }
}

impl TextInUse {
    /// Returns the text, or `None` when the active tab shows none of a file, or a comparison that is closed to whoever asks right now (COMPARE-105).
    pub fn find(app: &App) -> Option<Self> {
        if let Ok(comparison) = active_comparison(app) {
            let shown = comparison.read(app);
            shown.check_open_to_asker(app).ok()?;
            let side = shown.keyboard_side();
            let editor = shown.editor(side).clone();
            return Some(Self { editor, comparison: Some((comparison, side)) });
        }
        let entry = active_document(app).filter(DocumentEntry::is_file_document)?;
        Some(Self { editor: entry.main_view(app).downcast::<EditorView>().ok()?, comparison: None })
    }

    /// Returns the text for whoever waits for something before going on with it.
    pub fn downgrade(&self) -> WeakTextInUse {
        let comparison = self.comparison.as_ref().map(|(comparison, side)| (comparison.downgrade(), *side));
        WeakTextInUse { editor: self.editor.downgrade(), comparison }
    }

    /// Checks that whoever asks right now may use the file of the text, by its name and by where that was found to lead, and in a comparison both files
    /// (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns what an agent is told that may not.
    pub fn check_open_to_asker(&self, app: &App) -> Result<(), String> {
        match self.comparison() {
            Some(comparison) => comparison.read(app).check_open_to_asker(app),
            None => FileAccess::now(app).check(&self.file(app), self.editor.read(app).path_destination()),
        }
    }

    /// Returns the path of the file that the text is of. A side of a comparison with another file has its own, and every version of a file has that of the
    /// file.
    pub fn file(&self, app: &App) -> PathBuf {
        match &self.comparison {
            Some((comparison, ComparedSide::Left)) if comparison.read(app).is_of_two_files() => comparison.read(app).earlier_path().to_path_buf(),
            Some((comparison, _)) => comparison.read(app).document().read(app).file_path().to_path_buf(),
            None => self.editor.read(app).file_path().to_path_buf(),
        }
    }

    /// Returns whether the lines of the text are those of the file, because it is the open document and not a version of it.
    pub fn is_document(&self, app: &App) -> bool {
        self.comparison.as_ref().is_none_or(|(comparison, side)| *side == ComparedSide::Right && comparison.read(app).has_document())
    }

    /// Returns whether the open document is the text or stands beside it, so that what changes the document can be seen.
    pub fn has_document(&self, app: &App) -> bool {
        self.comparison().is_none_or(|comparison| comparison.read(app).has_document())
    }

    /// Returns the comparison that the text is a side of, if it is one.
    pub fn comparison(&self) -> Option<&Entity<ComparisonDocument>> {
        self.comparison.as_ref().map(|(comparison, _)| comparison)
    }

    /// Returns the text as it is now, once it is loaded.
    pub fn snapshot(&self, app: &App) -> Option<TextSnapshot> {
        self.editor.read(app).model().map(EditorModel::snapshot)
    }

    /// Returns where the main caret is.
    pub fn caret(&self, app: &App) -> Option<ByteOffset> {
        self.editor.read(app).model().map(|model| model.selection().head)
    }

    /// Returns the line of the main caret.
    pub fn caret_line(&self, app: &App) -> Option<LineIndex> {
        self.editor.read(app).model().map(EditorModel::caret_line)
    }

    /// Returns the lines that have some of the selection, or that of the caret when nothing is selected. With several carets there are none, because it is not
    /// known which are meant.
    pub fn lines(&self, app: &App) -> Option<Range<LineIndex>> {
        let model = self.editor.read(app).model().filter(|model| model.selections().is_single())?;
        let caret = model.caret_line();
        Some(selected_lines_of(model).unwrap_or_else(|| caret..LineIndex::new(caret.get().saturating_add(1))))
    }

    /// Returns whether something changed in `lines` of the document since the last commit, or right above or below them, as its marks say. It is not when the
    /// marks are others (EDITOR-135), or when the text is not the document.
    pub fn has_change_since_commit(&self, lines: &Range<LineIndex>, app: &App) -> bool {
        self.is_document(app) && self.document(app).read(app).change_tracking.has_change_since_commit_in(lines)
    }

    /// Returns whether the comparison that the text is a side of shows a difference in `lines` of the text, or right above or below them. It shows none before
    /// it is worked out, and there is none without a comparison.
    pub fn has_difference_in(&self, lines: &Range<LineIndex>, app: &App) -> bool {
        let Some((view, side)) = &self.comparison else { return false };
        let Some(compared) = view.read(app).comparison(app) else { return false };
        (0..compared.difference_count()).filter_map(|index| compared.difference(index)).any(|difference| {
            let changed = match side {
                ComparedSide::Left => difference.left_lines,
                ComparedSide::Right => difference.right_lines,
            };
            if changed.is_empty() { lines.start <= changed.start && changed.start <= lines.end } else { changed.start < lines.end && lines.start < changed.end }
        })
    }

    /// Puts the left lines of `parts` in the place of the right ones in the document, as one step of its history that is called `name`. The parts are of
    /// different differences of `comparison`, whose right text is that of the document and whose left one is `earlier`. When nothing differs any more, the text
    /// and how it is written are those of `earlier`, as after undoing the last difference of a comparison (COMPARE-082, COMPARE-086).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: the text is not the document, it was edited since it was compared, or it cannot be edited by whoever wants this.
    pub fn take_left_lines(
        &self,
        comparison: &TextComparison,
        parts: &[TextDifference],
        earlier: &ReadyText,
        name: &'static str,
        app: &mut App,
    ) -> Result<(), String> {
        if !self.is_document(app) {
            return Err("This text is a version of the file and cannot be edited.".to_owned());
        }
        let version = comparison.text(ComparedSide::Right).version();
        let step = TextStep { name: name.into(), version, edits: edits_with_left_lines(comparison, parts) };
        let made = self.editor.update(app, |view, context| view.make_step(step, context))?;
        if let Some(step_id) = made {
            let document = self.document(app).clone();
            document.update(app, |view, _| write_with_left_lines(view, step_id, comparison, (earlier.encoding, earlier.first_line_ending)));
        }
        Ok(())
    }

    /// Returns the editor whose marks are those of the file: in a comparison the document, which the editor at its right shows.
    fn document<'text>(&'text self, app: &'text App) -> &'text Entity<EditorView> {
        self.comparison().map_or(&self.editor, |comparison| comparison.read(app).document())
    }
}
