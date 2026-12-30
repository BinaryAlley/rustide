//! The new name and the marks at the places of an open rename in one editor (specs/editor/rename.md, RENAME-011 to RENAME-016): a preview, which leaves the
//! text as it is.

use std::{ops::Range, path::Path, sync::Arc};

use gpui::{AppContext as _, Context, Subscription, Task};
use rustide_editor::{ColumnLayout, DrawnNames, EditorError, EditorModel, NamePlaces, TextMarks};
use rustide_language::{ChangedFile, ChangedText, RenamedFile, Utf16Place};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_theme::ThemeColor;
use rustide_user_interface::{MarkBorder, TextMarkKind};
use rustide_workspace::FileToChange;

use crate::{
    EditorView,
    editor_commands::document_editor,
    quick_action_application::file_edits,
    rename_preview::{ConflictsByFile, DrawnPlaces, FilesToRename, OpenRenamePreview, RenameLook, RenamePreview},
};

/// The look that the kinds of marks have in common: over the marks of the symbol at the caret, below those of features.
const PLACE: TextMarkKind = TextMarkKind {
    id: "rename.place",
    order: 5,
    fill: |colors| colors.renamed_place,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.renamed_text),
    margin_icon: None,
    line_bar: None,
};

/// The place where the rename was started, before the first key (RENAME-012).
static START: TextMarkKind =
    TextMarkKind { id: "rename.start", fill: |colors| colors.renamed_start, border: Some(MarkBorder::Solid(|colors| colors.renamed_start_border)), ..PLACE };

/// The others, before the first key.
static OTHER: TextMarkKind = PLACE;

/// The place where the rename was started, once something was typed.
static START_TYPING: TextMarkKind = TextMarkKind { id: "rename.start-typing", fill: |colors| colors.renamed_start_typing, ..PLACE };

/// The others, once something was typed.
static OTHER_TYPING: TextMarkKind = TextMarkKind { id: "rename.place-typing", fill: |colors| colors.renamed_place_typing, ..PLACE };

/// Every place while the name is not valid (RENAME-013). The name keeps the color that it has as code.
static INVALID: TextMarkKind = TextMarkKind {
    id: "rename.invalid",
    fill: |colors| colors.renamed_invalid,
    border: Some(MarkBorder::Solid(|colors| colors.renamed_invalid_border)),
    text: None,
    ..PLACE
};

/// A place in conflict with the name (RENAME-016).
static CONFLICT: TextMarkKind = TextMarkKind {
    id: "rename.conflict",
    order: 6,
    fill: |_| ThemeColor::TRANSPARENT,
    border: Some(MarkBorder::Dashed(|colors| colors.renamed_conflict_border)),
    text: None,
    ..PLACE
};

/// What an editor draws of the open rename of the window.
#[derive(Debug, Default)]
pub(crate) struct RenameMarks {
    /// What the places were worked out for last, or are about to be.
    asked: Option<AskedPlaces>,
    /// Works them out.
    task: Option<Task<()>>,
    /// The places that are drawn.
    shown: Option<ShownPlaces>,
}

/// What the places are worked out for.
#[derive(Debug, Clone)]
struct AskedPlaces {
    /// The answer of the language service.
    files: Arc<FilesToRename>,
    /// The version of the editor's text.
    version: TextVersion,
}

impl AskedPlaces {
    /// Returns whether these are the places of `files` in the text at `version`.
    fn are_of(&self, files: &Arc<FilesToRename>, version: TextVersion) -> bool {
        Arc::ptr_eq(&self.files, files) && self.version == version
    }
}

/// The places that an editor draws.
#[derive(Debug)]
struct ShownPlaces {
    /// The version of its text.
    version: TextVersion,
    /// The places.
    places: Arc<NamePlaces>,
    /// The mark of the place where the rename was started, if it is in this text.
    start: Option<TextMarks>,
    /// The marks of the others.
    others: TextMarks,
    /// The marks of all.
    all: TextMarks,
    /// The marks of what is in conflict, with what they were made from.
    conflicts: Option<(Arc<ConflictsByFile>, TextMarks)>,
    /// Whether another name is drawn than the one in the text.
    draws_name: bool,
}

impl EditorView {
    /// Draws what the open rename of the window says in this editor too, while the returned subscription is kept.
    pub(crate) fn follow_open_rename(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<OpenRenamePreview>(Self::follow_rename_preview)
    }

    /// Brings the name and the marks up to date with the open rename and the text. Costs next to nothing without a rename, and with one no more for many
    /// places than for few, unless these are new.
    pub(crate) fn follow_rename_preview(&mut self, context: &mut Context<'_, Self>) {
        let Some(version) = self.model().map(EditorModel::version) else { return };
        // The text of another version than the file has now is not renamed.
        let preview = OpenRenamePreview::get(context).filter(|_| !self.shows_version()).cloned();
        let preview = preview.filter(|preview| preview.files.file(self.file_path()).is_some() || preview.conflicts.contains_key(self.file_path()));
        let Some(preview) = preview else {
            self.rename_marks.asked = None;
            self.rename_marks.task = None;
            self.hide_rename_preview(context);
            return;
        };
        if self.rename_marks.shown.as_ref().is_some_and(|shown| shown.version != version) {
            self.hide_rename_preview(context);
        }
        if self.rename_marks.asked.as_ref().is_none_or(|asked| !asked.are_of(&preview.files, version)) {
            self.work_out_rename_places(&preview, version, context);
        }
        // Until the places of another answer are there, those before stay.
        self.show_rename_preview(&preview, context);
    }

    /// Works out in the background where the places are in the text, which is at `version`, and draws them then.
    fn work_out_rename_places(&mut self, preview: &RenamePreview, version: TextVersion, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let (snapshot, layout) = (model.snapshot(), model.settings().column_layout());
        let path = self.file_path().to_path_buf();
        let known = DrawnPlaces::of(&path, context);
        let searched = self.searched_text(&preview.files, &snapshot, context);
        let files = Arc::clone(&preview.files);
        let working = context.background_spawn(async move {
            let places = places_in(files.file(&path), searched.as_ref(), &snapshot, layout, known)?;
            ShownPlaces::new(places, files.start_in(&path), version).inspect_err(|error| tracing::warn!(%error, "the places of a rename cannot be marked")).ok()
        });
        let task = context.spawn(async move |view, task_context| {
            let worked_out = working.await;
            let taken = view.update(task_context, |this, update_context| this.rename_places_worked_out(worked_out, version, update_context));
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before the places of a rename were drawn in it");
            }
        });
        self.rename_marks.asked = Some(AskedPlaces { files: Arc::clone(&preview.files), version });
        self.rename_marks.task = Some(task);
    }

    /// Returns the text that the places of this editor's file in `files` were found in, when it is known without reading the file. `snapshot` is the text of
    /// this editor.
    fn searched_text(&self, files: &FilesToRename, snapshot: &TextSnapshot, context: &Context<'_, Self>) -> Option<TextSnapshot> {
        let path = self.file_path();
        if let Some(text) = files.box_text(path) {
            return Some(text.clone());
        }
        let Some(ChangedText::Open(version)) = files.file(path).map(|file| &file.text) else { return None };
        // An editor that follows another one counts versions of its own.
        let own = self.owns_language_document().then(|| snapshot.clone());
        let other = document_editor(Some(&path.to_string_lossy()), context).ok().filter(|editor| *editor != context.entity());
        let of_document = other.and_then(|editor| editor.read(context).model().map(EditorModel::snapshot));
        own.into_iter().chain(of_document).find(|text| text.version() == *version)
    }

    /// Draws the places that were worked out for the text at `version`, or none, when it is another text than the one searched.
    fn rename_places_worked_out(&mut self, worked_out: Option<ShownPlaces>, version: TextVersion, context: &mut Context<'_, Self>) {
        self.rename_marks.task = None;
        self.hide_rename_preview(context);
        let is_current = self.model().is_some_and(|model| model.version() == version);
        let (Some(shown), Some(preview)) = (worked_out.filter(|_| is_current), OpenRenamePreview::get(context).cloned()) else { return };
        let path = self.file_path().to_path_buf();
        DrawnPlaces::note(&path, &shown.places, context);
        self.rename_marks.shown = Some(shown);
        self.show_rename_preview(&preview, context);
        // The marks of the symbol at the caret make way.
        self.follow_highlights(context);
    }

    /// Draws the name and the look of `preview` at the places that are known.
    fn show_rename_preview(&mut self, preview: &RenamePreview, context: &mut Context<'_, Self>) {
        let path = self.file_path().to_path_buf();
        let Some(shown) = self.rename_marks.shown.as_mut() else { return };
        shown.follow_conflicts(&preview.conflicts, &path);
        // An empty name has no width, so there is nothing to mark.
        let has_width = preview.name.as_ref().is_none_or(|name| !name.is_empty());
        let marked = |look: RenameLook, marks: Option<&TextMarks>| marks.filter(|_| has_width && preview.look == look).cloned();
        let kinds = [
            (&START, marked(RenameLook::Untouched, shown.start.as_ref())),
            (&OTHER, marked(RenameLook::Untouched, Some(&shown.others))),
            (&START_TYPING, marked(RenameLook::Typing, shown.start.as_ref())),
            (&OTHER_TYPING, marked(RenameLook::Typing, Some(&shown.others))),
            (&INVALID, marked(RenameLook::Invalid, Some(&shown.all))),
            (&CONFLICT, shown.conflicts.as_ref().map(|(_, marks)| marks.clone())),
        ];
        let names = preview.name.as_ref().map(|name| DrawnNames::new(Arc::clone(&shown.places), Arc::clone(name)));
        shown.draws_name = names.is_some() && !shown.places.ranges().is_empty();
        let changed = shown.draws_name.then(|| Arc::clone(shown.places.lines()));
        for (kind, marks) in kinds {
            self.marks.set(kind, marks);
        }
        if let Ok(model) = self.model_mut() {
            model.draw_names(names);
        }
        self.preview_changed_lines(changed);
        context.notify();
    }

    /// Draws the text as it is again, if a rename is drawn in it.
    fn hide_rename_preview(&mut self, context: &mut Context<'_, Self>) {
        if self.rename_marks.shown.take().is_none() {
            return;
        }
        for kind in [&START, &OTHER, &START_TYPING, &OTHER_TYPING, &INVALID, &CONFLICT] {
            self.marks.set(kind, None);
        }
        if let Ok(model) = self.model_mut() {
            model.draw_names(None);
        }
        self.preview_changed_lines(None);
        self.follow_highlights(context);
        context.notify();
    }

    /// Returns whether the places of a rename are marked in the text.
    pub(crate) const fn shows_rename(&self) -> bool {
        self.rename_marks.shown.is_some()
    }

    /// Returns whether another name is drawn than the one in the text, so that the document looks changed (RENAME-011).
    pub(crate) fn draws_other_name(&self) -> bool {
        self.rename_marks.shown.as_ref().is_some_and(|shown| shown.draws_name)
    }
}

impl ShownPlaces {
    /// Creates what is drawn at `places` of the text at `version`, where the rename was started at the one that begins at `start`, if any.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::MarksOutOfOrder`] when the places cannot be marked.
    fn new(places: Arc<NamePlaces>, start: Option<ByteOffset>, version: TextVersion) -> Result<Self, EditorError> {
        let all = TextMarks::new(Arc::clone(places.ranges()), version)?;
        let first = start.and_then(|offset| places.ranges().binary_search_by_key(&offset, |place| place.start).ok());
        let at_start = first.and_then(|index| places.ranges().get(index)).map(|place| TextMarks::new(Arc::from([place.clone()]), version)).transpose()?;
        Ok(Self { version, others: all.leaving_out(first), start: at_start, all, places, conflicts: None, draws_name: false })
    }

    /// Takes over what `conflicts` has for the file at `path`, unless that is known. The language service names at most 1,000 (RENAME-027).
    fn follow_conflicts(&mut self, conflicts: &Arc<ConflictsByFile>, path: &Path) {
        if self.conflicts.as_ref().is_some_and(|(known, _)| Arc::ptr_eq(known, conflicts)) {
            return;
        }
        let snapshot = self.places.snapshot();
        let mut end = ByteOffset::default();
        let ranges = conflicts.get(path).into_iter().flatten().map(|range| in_bytes(snapshot, range)).filter(|range| {
            // What reaches past the text, or lies over another one, cannot be marked.
            let is_free = range.start >= end && !range.is_empty();
            if is_free {
                end = range.end;
            }
            is_free
        });
        let marks = TextMarks::new(ranges.collect(), self.version);
        self.conflicts = marks
            .inspect_err(|error| tracing::warn!(%error, "the conflicts of a rename cannot be marked"))
            .ok()
            .filter(|marks| marks.count() > 0)
            .map(|marks| (Arc::clone(conflicts), marks));
    }
}

/// Returns the bytes of `snapshot` at the code units of `range`, as far as they are in the text.
fn in_bytes(snapshot: &TextSnapshot, range: &Range<Utf16Place>) -> Range<ByteOffset> {
    let offset_of = |place: Utf16Place| snapshot.offset_of_utf16(usize::try_from(place.get()).unwrap_or(usize::MAX));
    offset_of(range.start)..offset_of(range.end)
}

/// Returns where the places of `file` are in `text`, or `None` when it is not the text that was searched, which is `searched` when that is known. `known` is
/// what another editor draws for the file. This reads all of a long text, so it belongs on a background thread.
fn places_in(
    file: Option<&RenamedFile>,
    searched: Option<&TextSnapshot>,
    text: &TextSnapshot,
    layout: ColumnLayout,
    known: Option<Arc<NamePlaces>>,
) -> Option<Arc<NamePlaces>> {
    let ranges: Arc<[Range<ByteOffset>]> = match file {
        Some(file) if is_searched(file, searched, text) => file.places.iter().map(|place| in_bytes(text, &place.range)).collect(),
        Some(_) => return None,
        // A file can have conflicts alone.
        None => Arc::default(),
    };
    if let Some(shared) = known.filter(|known| *known.ranges() == ranges && known.snapshot().is_same_text(text)) {
        return Some(shared);
    }
    NamePlaces::new(text.clone(), ranges, layout)
        .inspect_err(|error| tracing::warn!(%error, "a language service told places of a rename that are not in the text"))
        .ok()
        .map(Arc::new)
}

/// Returns whether `text` is the one that the places of `file` were found in, which is `searched` when that is known.
fn is_searched(file: &RenamedFile, searched: Option<&TextSnapshot>, text: &TextSnapshot) -> bool {
    if let Some(searched) = searched {
        return searched.is_same_text(text);
    }
    match &file.text {
        ChangedText::Open(_) => false,
        ChangedText::Closed(_) => {
            let checked = FileToChange::check_all(vec![file_edits(ChangedFile { path: file.path.clone(), text: file.text.clone(), edits: Vec::new() })]);
            checked.is_ok_and(|files| files.first().is_some_and(|expected| expected.expected().is(text)))
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/rename_marks.rs"]
mod tests;
