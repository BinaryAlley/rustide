//! The [`PlacesToLookIn`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Entity};
use rustide_platform::{PathDestination, is_same_path, normalize_lexically};
use rustide_text::{Bias, ByteOffset, TextSnapshot};
use rustide_text_search::SearchedParts;
use rustide_user_interface::{DocumentEntry, DocumentWell, FileAccess, SolutionService, SystemEncoding};
use rustide_workspace::{NodeId, SolutionTree};
use serde_json::{Value, json};

use crate::{
    chosen_folders::ChosenFolders,
    file_types::FileTypes,
    files_to_search::{FileListing, FilesToSearch},
    find_step::StepStart,
    look_in::LookIn,
    path_key::PathKey,
    search_access::{FOLDER_REFUSAL, SearchAccess},
    search_choices::SearchChoices,
    search_place::SearchPlace,
    search_round::{DocumentCaret, FileStand, RoundCourse, RoundOrigin, RoundStand},
    searched_text_part::SearchedTextPart,
};

/// The places to look in as they are now: which project, folder and document the current ones are, and which files belong to them (FINDFILES-010).
#[derive(Debug, Clone)]
pub(crate) struct PlacesToLookIn {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The folder that the user searched last, which is the current directory while no document is open.
    last_folder: Option<PathBuf>,
}

impl PlacesToLookIn {
    /// Creates the places of `solution` and `documents`.
    pub(crate) fn new(solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) -> Self {
        Self { solution: solution.clone(), documents: documents.clone(), last_folder: None }
    }

    /// Returns the open documents.
    pub(crate) const fn documents(&self) -> &Entity<DocumentWell> {
        &self.documents
    }

    /// Returns the file of the open solution.
    pub(crate) fn solution_path(&self, app: &App) -> Option<PathBuf> {
        self.solution.read(app).session().map(|session| session.solution().path().to_path_buf())
    }

    /// Remembers that the user searched `place`.
    pub(crate) fn remember(&mut self, place: &SearchPlace) {
        if let SearchPlace::Folder(folder) = place {
            self.last_folder = Some(folder.clone());
        }
    }

    /// Returns the place that `look_in` stands for now.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) fn place(&self, look_in: &LookIn, app: &App) -> Result<SearchPlace, String> {
        let active_path = self.documents.read(app).active().map(DocumentEntry::path);
        let no_document = || "No document is open.".to_owned();
        match look_in {
            LookIn::EntireSolution => self.tree(app).map(|_| SearchPlace::Solution),
            LookIn::CurrentProject => {
                let tree = self.tree(app)?;
                let project = tree.project_of(active_path.ok_or_else(no_document)?).and_then(|node_id| tree.node(node_id));
                project.map(|node| SearchPlace::Project(node.key().clone())).ok_or_else(|| "The active document belongs to no project.".to_owned())
            }
            LookIn::CurrentDirectory => self.current_directory(app).map(|folder| SearchPlace::Folder(folder.to_path_buf())).ok_or_else(no_document),
            LookIn::AllOpenDocuments => active_path.map(|_| SearchPlace::OpenDocuments).ok_or_else(no_document),
            LookIn::CurrentDocument => active_path.map(|path| SearchPlace::Document(path.to_path_buf())).ok_or_else(no_document),
            LookIn::Folders(folders) => Ok(SearchPlace::Folders(folders.paths())),
        }
    }

    /// Returns the place for `parts` of the active document, which the results call `label`.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    pub(crate) fn part_of_document(&self, parts: SearchedParts, label: &str, app: &App) -> Result<SearchPlace, String> {
        let entry = self.documents.read(app).active().ok_or("No document is open.")?;
        SearchedTextPart::of_document(entry, parts, label, app).map(SearchPlace::Part)
    }

    /// Returns the place for the text of the tool window with the identifier `id`, or for the parts of it that come with what the results call them.
    ///
    /// # Errors
    ///
    /// Returns that it shows no text.
    pub(crate) fn text_of_tool_window(id: &str, part: Option<(SearchedParts, String)>, app: &App) -> Result<SearchPlace, String> {
        let (parts, label) = part.map_or_else(|| (None, LookIn::CurrentDocument.label().to_owned()), |(parts, name)| (Some(parts), name));
        SearchedTextPart::of_tool_window(id, parts, &label, app).map(SearchPlace::Part)
    }

    /// Returns where `place` is now: a part of a document has moved with the edits there (QUICKFIND-017).
    ///
    /// # Errors
    ///
    /// Returns why nobody knows.
    pub(crate) fn moved(place: &SearchPlace, app: &App) -> Result<SearchPlace, String> {
        if let SearchPlace::Part(part) = place { part.moved(app).map(SearchPlace::Part) } else { Ok(place.clone()) }
    }

    /// Returns what a search in `place` that starts now looks at, with the file types and the miscellaneous files as `choices` say.
    ///
    /// # Errors
    ///
    /// Returns why the place is not there any more.
    pub(crate) fn files_in(&self, place: &SearchPlace, choices: &SearchChoices, app: &App) -> Result<FilesToSearch, String> {
        let well = self.documents.read(app);
        let listing = match place {
            SearchPlace::Solution => {
                let tree = self.tree(app)?;
                let node_id = tree.root();
                FileListing::Tree { tree, node_id, has_miscellaneous_files: choices.should_include_miscellaneous_files }
            }
            SearchPlace::Project(key) => {
                let tree = self.tree(app)?;
                let project: Option<NodeId> = tree.find(key);
                let node_id = project.ok_or_else(|| "The project that was searched is not in the solution any more.".to_owned())?;
                FileListing::Tree { tree, node_id, has_miscellaneous_files: false }
            }
            SearchPlace::Folder(folder) => FileListing::Folder(folder.clone()),
            SearchPlace::Folders(folders) => FileListing::Folders(folders.clone()),
            SearchPlace::OpenDocuments => FileListing::Files(well.documents().into_iter().map(|entry| entry.path().to_path_buf()).collect()),
            SearchPlace::Document(path) => FileListing::Files(vec![path.clone()]),
            SearchPlace::Part(part) => FileListing::Part(part.to_search(app)?),
        };
        let documents = well.documents().into_iter().map(|entry| (entry.path().to_path_buf(), entry.text_snapshot(app))).collect();
        // Whoever searches the document in front of them means it, whatever its type is.
        let file_types = if matches!(place, SearchPlace::Document(_) | SearchPlace::Part(_)) { FileTypes::ALL_FILES } else { choices.file_types.clone() };
        Ok(FilesToSearch { listing, file_types, has_subfolders: choices.should_include_subfolders, solution_folder: self.solution_folder(app), documents })
    }

    /// Returns what a search in `place` may read for whoever starts it right now.
    ///
    /// # Errors
    ///
    /// Returns that it may not even look which files there are, as far as that is known without asking the disk: an agent does not reach another computer or a
    /// closed folder by it. [`FilesToSearch::check`] finds out the rest.
    pub(crate) fn access(&self, place: &SearchPlace, app: &App) -> Result<Arc<SearchAccess>, String> {
        let access = SearchAccess::new(FileAccess::now(app)).with_detection(SystemEncoding::detection(app));
        let is_closed = |folder: &PathBuf| {
            let destination = self.known_destination(folder, app);
            access.check_folder(folder).is_err() || destination.is_some_and(|known| SearchAccess::check_for(&FileAccess::now(app), folder, &known).is_err())
        };
        if place.folders().iter().any(is_closed) { Err(FOLDER_REFUSAL.to_owned()) } else { Ok(Arc::new(access)) }
    }

    /// Returns where `folder` leads if an open document in it tells: where its own path was found to lead, without the name of the file. A file with another
    /// name there is behind a link of its own and tells nothing.
    fn known_destination(&self, folder: &Path, app: &App) -> Option<PathDestination> {
        self.documents.read(app).documents().into_iter().filter(|entry| entry.path().parent().is_some_and(|parent| is_same_path(parent, folder))).find_map(
            |entry| {
                let destination = entry.destination(app)?;
                let path = destination.path()?;
                let is_own_name = is_same_path(Path::new(path.file_name()?), Path::new(entry.path().file_name()?));
                path.parent().filter(|_| is_own_name).map(PathDestination::by_name)
            },
        )
    }

    /// Returns what a step of a round has to know that is as far as `stand` says, or that begins without it.
    pub(crate) fn round_course(&self, stand: Option<RoundStand>, app: &App) -> RoundCourse {
        let well = self.documents.read(app);
        let going = stand.and_then(|known| {
            let Some(origin) = known.in_file.origin else { return Some(known) };
            // A step goes on only in the document in which the round is, which is the active one. When nobody knows the place any more, a new round begins.
            let surface = well.active()?.text_surface(app).ok()??;
            let version = surface.text_snapshot(app)?.version();
            let offset = surface.map_offset(ByteOffset::new(origin.offset), origin.version, Bias::Left, app)?.get();
            Some(RoundStand { in_file: FileStand { origin: Some(RoundOrigin { offset, version }), ..known.in_file }, ..known })
        });
        let carets = well.documents().into_iter().filter_map(|entry| Some((key_of(entry.path()), caret_of(entry, app)?)));
        RoundCourse { going, carets: carets.collect() }
    }

    /// Returns where a find step starts: at the caret of the active document.
    pub(crate) fn step_start(&self, app: &App) -> Option<StepStart> {
        let entry = self.documents.read(app).active()?;
        Some(StepStart { key: key_of(entry.path()), selection: caret_of(entry, app)?.selection })
    }

    /// Returns the path and the text of the active document.
    pub(crate) fn active_text(&self, app: &App) -> Option<(PathBuf, TextSnapshot)> {
        let entry = self.documents.read(app).active()?;
        Some((entry.path().to_path_buf(), entry.text_snapshot(app)?))
    }

    /// Returns the path by which the file at `path` is open, which can be written in another way, if it is.
    pub(crate) fn open_path(&self, path: &Path, app: &App) -> Option<PathBuf> {
        self.documents.read(app).find(path).map(|entry| entry.path().to_path_buf())
    }

    /// Returns the list of the places as automation shows it: each with its name, its label and whether it is there now (FINDFILES-010).
    pub(crate) fn to_json(&self, app: &App) -> Vec<Value> {
        let choice = |look_in: LookIn| json!({ "id": look_in.name(), "label": self.label(&look_in, app), "isAvailable": self.place(&look_in, app).is_ok() });
        Self::all(app).map(choice).collect()
    }

    /// Returns the rows of the list: the places that are there now, each with what the list calls it.
    pub(crate) fn rows(&self, app: &App) -> Vec<(LookIn, String)> {
        let available = Self::all(app).filter(|look_in| self.place(look_in, app).is_ok());
        available.map(|look_in| (self.label(&look_in, app), look_in)).map(|(label, look_in)| (look_in, label)).collect()
    }

    /// Returns the place or the folders that `written` in the box Look in stands for. The label of a place stands for it in any case, that of the current
    /// directory with the path of any folder behind it or without one (FINDFILES-082).
    ///
    /// # Errors
    ///
    /// Returns why it is neither.
    pub(crate) fn written(written: &str) -> Result<LookIn, String> {
        let text = written.trim().to_lowercase();
        let is_called = |look_in: &LookIn| {
            let behind = text.strip_prefix(&look_in.label().to_lowercase());
            behind.is_some_and(|rest| rest.is_empty() || (*look_in == LookIn::CurrentDirectory && rest.starts_with(" (") && rest.ends_with(')')))
        };
        LookIn::PLACES.into_iter().find(is_called).map_or_else(|| ChosenFolders::new(written).map(LookIn::Folders), Ok)
    }

    /// Returns everything in the list: the places that are always there, and the folders that were searched last (FINDFILES-081).
    fn all(app: &App) -> impl Iterator<Item = LookIn> {
        LookIn::PLACES.into_iter().chain(ChosenFolders::earlier(app).into_iter().map(LookIn::Folders))
    }

    /// Returns what the list calls `look_in` now: the current directory has its path behind it.
    pub(crate) fn label(&self, look_in: &LookIn, app: &App) -> String {
        let folder = self.current_directory(app).filter(|_| *look_in == LookIn::CurrentDirectory);
        folder.map_or_else(|| look_in.label().to_owned(), |path| format!("{} ({})", look_in.label(), path.display()))
    }

    /// Returns the current directory: the folder of the active document, or else the one that was searched last.
    fn current_directory<'app>(&'app self, app: &'app App) -> Option<&'app Path> {
        self.documents.read(app).active().and_then(|entry| entry.path().parent()).or(self.last_folder.as_deref())
    }

    /// Returns the tree of the open solution.
    fn tree(&self, app: &App) -> Result<Arc<SolutionTree>, String> {
        self.solution.read(app).tree().ok_or_else(|| "No solution is open.".to_owned())
    }

    /// Returns the folder of the open solution.
    fn solution_folder(&self, app: &App) -> Option<PathBuf> {
        self.solution.read(app).session().map(|session| session.solution().folder().to_path_buf())
    }
}

/// Returns what is selected in the document of `entry`, or `None` while that has no text.
fn caret_of(entry: &DocumentEntry, app: &App) -> Option<DocumentCaret> {
    let (text, selected) = (entry.text_snapshot(app)?, entry.selected_range(app)?);
    Some(DocumentCaret { selection: text.offset_of(selected.start).get()..text.offset_of(selected.end).get(), version: text.version() })
}

/// Returns the key of the file at `path`.
pub(crate) fn key_of(path: &Path) -> PathKey {
    PathKey::new(&normalize_lexically(path))
}
