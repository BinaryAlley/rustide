//! What every editor of the window draws while a rename is open (specs/editor/rename.md, RENAME-011 to RENAME-016). The editor with the box says it, and the
//! others follow; `rename_marks` draws it in an editor.

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

use gpui::{App, BorrowAppContext as _, Global};
use rustide_editor::NamePlaces;
use rustide_language::{RenameConflict, RenamedFile, RenamedSymbol, Utf16Place};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::rename::MAXIMUM_NAME_LENGTH;

/// The most code units of a name that is drawn: as many as one may have (RENAME-011).
const MAXIMUM_DRAWN_LENGTH: usize = MAXIMUM_NAME_LENGTH;

/// How the places look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenameLook {
    /// Nothing was typed yet.
    Untouched,
    /// A name was typed.
    Typing,
    /// What was typed cannot be a name (RENAME-013).
    Invalid,
}

impl RenameLook {
    /// Returns the name in the state for automation.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Untouched => "start",
            Self::Typing => "typing",
            Self::Invalid => "invalid",
        }
    }
}

/// The places that an open rename will change, as the language service told them. They are the same for every name that is typed.
#[derive(Debug)]
pub(crate) struct FilesToRename {
    /// The places by file.
    files: HashMap<PathBuf, RenamedFile>,
    /// The file with the box.
    box_path: PathBuf,
    /// Its text.
    box_text: TextSnapshot,
    /// Where the name begins there at which the rename was started.
    start: ByteOffset,
}

impl FilesToRename {
    /// Creates the places of `symbol`, whose box is in the file at `box_path` with the text `box_text`.
    pub(crate) fn new(symbol: &RenamedSymbol, box_path: &Path, box_text: &TextSnapshot) -> Self {
        Self {
            files: symbol.files.iter().map(|file| (file.path.clone(), file.clone())).collect(),
            box_path: box_path.to_path_buf(),
            box_text: box_text.clone(),
            start: symbol.range.start,
        }
    }

    /// Returns the places in the file at `path`, if it has any.
    pub(crate) fn file(&self, path: &Path) -> Option<&RenamedFile> {
        self.files.get(path)
    }

    /// Returns the text of the file at `path` when the box is there.
    pub(crate) fn box_text(&self, path: &Path) -> Option<&TextSnapshot> {
        (path == self.box_path).then_some(&self.box_text)
    }

    /// Returns where the name begins in the file at `path` at which the rename was started, if it is there.
    pub(crate) fn start_in(&self, path: &Path) -> Option<ByteOffset> {
        (path == self.box_path).then_some(self.start)
    }
}

/// The places by file that are in conflict with a name (RENAME-016).
pub(crate) type ConflictsByFile = HashMap<PathBuf, Vec<Range<Utf16Place>>>;

/// Returns `conflicts` by file, in the order of the text.
pub(crate) fn by_file(conflicts: &[RenameConflict]) -> ConflictsByFile {
    let mut files = ConflictsByFile::new();
    for conflict in conflicts {
        files.entry(conflict.path.clone()).or_default().push(conflict.range.clone());
    }
    for ranges in files.values_mut() {
        ranges.sort_by_key(|range| (range.start, range.end));
    }
    files
}

/// What is drawn of an open rename. A copy costs nothing, and a key changes only the name and the look, however many places there are.
#[derive(Debug, Clone)]
pub(crate) struct RenamePreview {
    /// The places.
    pub(crate) files: Arc<FilesToRename>,
    /// The name to draw in place of the one in the text, or `None` for that one.
    pub(crate) name: Option<Arc<str>>,
    /// How the places look.
    pub(crate) look: RenameLook,
    /// What is in conflict with the name.
    pub(crate) conflicts: Arc<ConflictsByFile>,
}

/// The [`RenamePreview`] of the window, whose changes the editors observe. The whole window has one open rename at a time (RENAME-018).
#[derive(Debug, Default)]
pub(crate) struct OpenRenamePreview(Option<RenamePreview>);

impl Global for OpenRenamePreview {}

impl OpenRenamePreview {
    /// Shows `preview` in every editor, or the texts as they are.
    pub(crate) fn show(preview: Option<RenamePreview>, app: &mut App) {
        if preview.is_some() || Self::get(app).is_some() {
            app.set_global(Self(preview));
        }
    }

    /// Returns what is shown.
    pub(crate) fn get(app: &App) -> Option<&RenamePreview> {
        app.try_global::<Self>()?.0.as_ref()
    }
}

/// The places by file that editors draw now. An editor holds those it draws, so that an entry ends with the last one.
#[derive(Debug, Default)]
pub(crate) struct DrawnPlaces(HashMap<PathBuf, Weak<NamePlaces>>);

impl Global for DrawnPlaces {}

impl DrawnPlaces {
    /// Returns the places that an editor draws in the file at `path` now, if one does.
    pub(crate) fn of(path: &Path, app: &App) -> Option<Arc<NamePlaces>> {
        app.try_global::<Self>()?.0.get(path)?.upgrade()
    }

    /// Notes that an editor draws `places` in the file at `path`.
    pub(crate) fn note(path: &Path, places: &Arc<NamePlaces>, app: &mut App) {
        app.update_default_global(|drawn: &mut Self, _| {
            drawn.0.retain(|_, known| known.strong_count() > 0);
            drawn.0.insert(path.to_path_buf(), Arc::downgrade(places));
        });
    }

    /// Returns the files in which an editor draws places now, in the order of their paths, each with how many these are.
    pub(crate) fn counts(app: &App) -> Vec<(&Path, usize)> {
        let known = app.try_global::<Self>().into_iter().flat_map(|drawn| &drawn.0);
        let mut files: Vec<_> = known.filter_map(|(path, places)| Some((path.as_path(), places.upgrade()?.ranges().len()))).collect();
        files.sort_unstable();
        files
    }
}

/// Returns `name` as it is drawn: not more of it than a name may have.
pub(crate) fn drawn_part(name: &str) -> Arc<str> {
    let mut length = 0_usize;
    let is_drawn = |character: &char| {
        length = length.saturating_add(character.len_utf16());
        length <= MAXIMUM_DRAWN_LENGTH
    };
    name.chars().take_while(is_drawn).collect::<String>().into()
}

#[cfg(test)]
#[path = "../tests/unit/rename_preview.rs"]
mod tests;
