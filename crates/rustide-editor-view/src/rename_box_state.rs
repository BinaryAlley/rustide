//! The open rename as automation reads it (RENAME-023, RENAME-034 and RENAME-035).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Task};
use rustide_editor::EditorModel;
use rustide_language::{ChangedFile, ChangedText, RenameOverloads, RenamePlace, RenamedFile};
use rustide_platform::PathDestination;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{FileAccess, StatePart};
use rustide_workspace::{FileToChange, TextFile};
use serde_json::{Value, json};

use crate::{
    EditorView, editor_commands::document_editor, quick_action_application::file_edits, rename_box::NameVerdict, rename_options::RenameOption,
    rename_preview::DrawnPlaces,
};

/// A file with places that a rename will change, with their lines.
#[derive(Debug, Clone)]
pub(crate) struct ListedFile {
    /// The file.
    path: PathBuf,
    /// Where its path leads.
    destination: PathDestination,
    /// The line and the column of each place, counted from 1, or `None` when the file has another text now.
    places: Arc<[Option<(usize, usize)>]>,
}

impl EditorView {
    /// Looks up the lines of all places in the background, and where the paths of their files lead now. The task ends when [`Self::rename_state`] has them.
    pub(crate) fn list_rename_places(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let Some(open) = self.rename_box.as_ref() else { return Task::ready(()) };
        let Some(files) = open.places.as_ref().map(|symbol| symbol.files.clone()) else { return Task::ready(()) };
        let (version, known) = (open.snapshot.version(), open.listed.clone());
        let mut texts = HashMap::from([(self.file_path().to_path_buf(), open.snapshot.clone())]);
        for file in files.iter().filter(|file| matches!(file.text, ChangedText::Open(_)) && file.path != self.file_path()) {
            let editor = document_editor(Some(&file.path.to_string_lossy()), context).ok();
            if let Some(snapshot) = editor.and_then(|editor| editor.read(context).model().map(EditorModel::snapshot)) {
                texts.insert(file.path.clone(), snapshot);
            }
        }
        let listing = context.background_spawn(async move {
            // The lines stay for as long as the places do. Where a path leads can change at any time.
            known.map_or_else(
                || files.iter().map(|file| list_file(file, texts.get(&file.path))).collect::<Arc<[ListedFile]>>(),
                |known| known.iter().map(|file| ListedFile { destination: PathDestination::of(&file.path), ..file.clone() }).collect(),
            )
        });
        context.spawn(async move |view, task_context| {
            let listed = listing.await;
            let taken = view.update(task_context, |this, _| {
                if let Some(now) = this.rename_box.as_mut().filter(|now| now.places.is_some() && now.snapshot.version() == version) {
                    now.listed = Some(listed);
                }
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before the places of its rename were listed");
            }
        })
    }

    /// Returns the open rename for whoever reads it, with the places of `part`, or `null` without one.
    pub(crate) fn rename_state(&self, part: StatePart, app: &App) -> Value {
        let Some(open) = self.rename_box.as_ref() else { return Value::Null };
        if self.check_text_may_be_taken(app).is_err() {
            return json!({ "isClosedToYou": true });
        }
        let access = FileAccess::now(app);
        let (files, omitted): (Vec<&ListedFile>, Vec<&ListedFile>) =
            open.listed.iter().flat_map(|listed| listed.iter()).partition(|file| access.check(&file.path, Some(&file.destination)).is_ok());
        let places = files.iter().flat_map(|file| file.places.iter().map(move |place| (&file.path, place))).skip(part.start()).map(|(path, place)| {
            let (line, column) = place.unzip();
            json!({ "path": path.to_string_lossy(), "line": line, "column": column })
        });
        let changes = open.known_changes();
        let symbol = open.places.as_ref();
        let preview = open.preview();
        let conflicts_in = |path: &Path| preview.as_ref().and_then(|preview| preview.conflicts.get(path)).map_or(0, Vec::len);
        let destinations: HashMap<&Path, &PathDestination> =
            open.listed.iter().flat_map(|listed| listed.iter()).map(|file| (file.path.as_path(), &file.destination)).collect();
        let may_read = |path: &Path| match destinations.get(path) {
            Some(destination) => access.check(path, Some(destination)).is_ok(),
            // The file has conflicts alone, or the places are being asked for again: where its path leads was not looked up.
            None => access.check_told_file(path, None).is_ok(),
        };
        // An agent does not learn from a number how much there is in files that are closed to it.
        let counted = symbol.map(|known| known.files.iter().filter(|file| may_read(&file.path)).collect::<Vec<_>>());
        let conflicts_by_file = changes.and(preview.as_ref()).map(|shown| &shown.conflicts);
        let conflict_count = conflicts_by_file.map(|known| known.iter().filter(|(path, _)| may_read(path)).map(|(_, ranges)| ranges.len()).sum::<usize>());
        let has_omitted_conflicts = conflicts_by_file.is_some_and(|known| known.keys().any(|path| !may_read(path)));
        let drawn = DrawnPlaces::counts(app).into_iter().filter(|(path, _)| may_read(path));
        let drawn: Vec<Value> =
            drawn.map(|(path, count)| json!({ "path": path.to_string_lossy(), "placeCount": count, "conflictCount": conflicts_in(path) })).collect();
        json!({
            "path": self.file_path().to_string_lossy(),
            "oldName": open.old_name,
            "newName": open.new_name,
            "isSearching": symbol.is_none(),
            "isValid": open.verdict() != NameVerdict::Invalid,
            "isBeingMade": self.is_rename_being_made(),
            "referenceCount": counted.as_ref().map(|told| told.iter().map(|file| file.places.len()).sum::<usize>()),
            "fileCount": counted.as_ref().map(Vec::len),
            "conflictCount": conflict_count,
            "hasMoreConflicts": changes.is_some_and(|known| known.has_more_conflicts),
            "includeOverloads": open.options.is_on(RenameOption::Overloads),
            "includeComments": open.options.is_on(RenameOption::Comments),
            "includeStrings": open.options.is_on(RenameOption::Strings),
            "renameFile": open.type_file().state(symbol.is_none(), &access),
            "overloads": symbol.map(|known| overloads_name(known.overloads)),
            "areOptionsShown": open.options.are_shown(),
            "arePlacesListed": open.listed.is_some(),
            "hasOmittedPlaces": !omitted.is_empty() || has_omitted_conflicts,
            "placeCount": files.iter().map(|file| file.places.len()).sum::<usize>(),
            "drawnName": preview.as_ref().and_then(|preview| preview.name.as_deref()),
            "marks": preview.as_ref().map_or("none", |preview| preview.look.name()),
            "drawnIn": drawn,
            "firstPlace": part.start(),
            "places": part.read_items(places),
        })
    }
}

/// Returns what the state calls `overloads`.
const fn overloads_name(overloads: RenameOverloads) -> &'static str {
    match overloads {
        RenameOverloads::None => "none",
        RenameOverloads::Optional => "optional",
        RenameOverloads::Always => "always",
    }
}

/// Returns `file` with the lines of its places. Its text is `open_text`, or is read, so this belongs on a background thread.
fn list_file(file: &RenamedFile, open_text: Option<&TextSnapshot>) -> ListedFile {
    let text = match (&file.text, open_text) {
        (ChangedText::Open(version), Some(text)) => (text.version() == *version).then(|| text.clone()),
        (ChangedText::Open(_), None) => None,
        (ChangedText::Closed(_), _) => read_expected(file),
    };
    let line_and_column = |place: &RenamePlace| {
        let snapshot = text.as_ref()?;
        let offset = snapshot.offset_of_utf16(usize::try_from(place.range.start.get()).ok()?);
        let line = snapshot.line_of(offset);
        let column = snapshot.character_count_in(snapshot.line_start(line)?..offset);
        Some((line.get().saturating_add(1), column.saturating_add(1)))
    };
    ListedFile { path: file.path.clone(), destination: PathDestination::of(&file.path), places: file.places.iter().map(line_and_column).collect() }
}

/// Returns the text of `file`, which is not open, when it is the one that its places are for.
fn read_expected(file: &RenamedFile) -> Option<TextSnapshot> {
    let checked = FileToChange::check_all(vec![file_edits(ChangedFile { path: file.path.clone(), text: file.text.clone(), edits: Vec::new() })]).ok()?;
    let read = TextFile::read(&file.path).inspect_err(|error| tracing::debug!(%error, "a file with places of a rename cannot be read")).ok()?;
    let text = TextSnapshot::new(&read.text, TextVersion::default());
    checked.first().is_some_and(|expected| expected.expected().is(&text)).then_some(text)
}
