//! The [`DocumentView`] trait.

use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::{AnyView, App, AppContext as _, Context, Entity, Focusable, Render, SharedString, Task};
use rustide_commands::Guarded;
use rustide_editor::{PreparedChange, StepId, TextToChange};
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineIndex, ReversibleEdits, TextPosition, TextSnapshot};
use rustide_workspace::{DocumentPlace, FileFingerprint, FileKind, TabWords};
use serde_json::Value;

use crate::{
    DocumentEntry, DocumentSave, DocumentSaveAs, DocumentVisibility, RecoveredText, SaveTarget, SecondView, TextFromDisk, TextPart, TextStep,
    TextSurfaceHandle, UndoDirection, UnsavedText, WritingStart, file_icon,
};

/// The view of an open document, implemented by every document editor. The document well shows it under a tab.
///
/// The navigation history (specs/shell/navigation-history.md) reads a document's caret and lines through
/// [`DocumentView::caret_position`] and [`DocumentView::line_text`], and goes back to a place with
/// [`DocumentView::go_to_position`]. An editor that shows no text keeps their defaults: its places are at its start
/// and their rows show the line number. An editor that shows text also reports its caret movements and edits to
/// [`crate::NavigationService`].
///
/// What searches documents and goes to what it found, such as Find in Files (specs/search/find-in-files.md), reads their text with
/// [`DocumentView::text_snapshot`] and [`DocumentView::selected_range`] and selects it with [`DocumentView::select_range`]. A document whose editor shows no
/// text keeps their defaults, and its file is searched instead.
///
/// Undo and Redo, their keys, their lists and their states (specs/shell/undo-redo.md) reach a document's history of steps through
/// [`DocumentView::step_count`], [`DocumentView::step_names`] and [`DocumentView::take_steps`]. A document without a history keeps
/// their defaults: it has nothing to undo. A document with one notifies its view when the history changes, and the buttons and
/// rows follow. The first two are called each time a list is drawn, so they must not cost more when the history is longer.
///
/// What changes the text of several files at once, such as Replace All, does it with [`DocumentView::change_text`], and takes it back in all of them as one
/// global action ([`crate::GlobalActions`]), for which it has to find its steps again with [`DocumentView::step_ids`]. A change that can have very many places
/// is worked out in the background instead, from [`DocumentView::text_to_change`], and put in place with [`DocumentView::put_change`], which must not take
/// longer the more places there are (AGENTS.md rule 24).
///
/// Documents that were open with a solution come back with it (specs/shell/solution-folder-state.md, SOLSTATE-020 to SOLSTATE-034), however many there are. An
/// editor remembers where the user was with [`DocumentView::place`] and [`DocumentView::put_place`]. It takes its turn with [`crate::ReadingTurns::take`] when
/// it is asked to open its file, and waits for it in the background right before it reads. When it stands in line
/// ([`crate::PendingTurn::is_in_line`]), it asks nothing of a language service or another program before it is shown for the first time.
///
/// Some files are closed to AI agents, and [`crate::FileAccess`] decides which (GITBASE-098, MCPOPTIONS-054). The shell asks it before it lets an agent open,
/// save or undo in a document. The editor does what only it can:
///
/// - It takes [`crate::FileAccess::now`] when it is asked to open its file, and calls [`crate::FileAccess::follow`] in the background right before it reads the
///   file. When that says no, it shows the reason in place of the file and returns `true` from [`DocumentView::is_refused`]; otherwise it keeps the result for
///   [`DocumentView::destination`]. Between the two it waits with [`crate::FilesInChange::settled`] until nobody in Rustide is writing the file.
/// - It takes the value again when it is asked to save, and calls [`crate::FileAccess::place_to_write`] in the background right before it writes, to that
///   place.
/// - It checks before each change of its content, at the one place that all changes go through. A change that comes later than the command that asked for it is
///   made on behalf of whoever ran the command, with [`crate::CommandDispatcher::run_for`].
pub trait DocumentView: Render + Focusable {
    /// Returns the name shown on the document's tab.
    fn title(&self) -> SharedString;

    /// Returns the name shown on the tab when that names something which is kept from AI agents, such as a program of the user, with what an agent needs to
    /// read it. [`Self::title`] is then what every other agent reads in its place, everywhere, and [`Self::loss_on_closing`] is kept from the same agents.
    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        None
    }

    /// Returns what the tooltip of the tab says: the whole path. A document that is not a file says what it shows.
    fn tooltip(&self) -> SharedString {
        self.path().display().to_string().into()
    }

    /// Returns the path of the document's file.
    ///
    /// A document that is not a file, such as the Git Repository window, returns the identifier under which the document well keeps its tab and with which
    /// the document commands name it; [`Self::is_file_document`] is then false.
    fn path(&self) -> &Path;

    /// Returns whether this document shows a file. A document that shows something else, such as the Git Repository window, returns false: it has no tab
    /// color, whatever the setting says, and is kept apart from files by its identifier (DOCWELL-040).
    fn is_file_document(&self) -> bool {
        true
    }

    /// Returns whether the document closes with the solution, and with Close Document Tabs, whatever is unsaved in it (RECENTSLN-008). That is so for a
    /// document that shows a file. A view that is no document itself but shows versions of files, such as a comparison, says so here. It is asked once, when
    /// the document opens.
    fn closes_with_solution(&self) -> bool {
        self.is_file_document()
    }

    /// Returns the file of the project that this document is about, if it shows no file but one project, as a NuGet window does. While the tabs are colored by
    /// project, its tab has the color of that project (DOCWELL-040). It is asked once, when the document opens.
    fn colored_project(&self) -> Option<&Path> {
        None
    }

    /// Returns the name of the icon that stands at the document in the list of open documents (DOCWELL-030). By default it is that of its kind of file.
    fn icon_name(&self) -> &'static str {
        file_icon(FileKind::of_path(self.path()))
    }

    /// Returns whether the document has changes that are not saved; the tab then shows the modified marker, and
    /// closing the document or quitting asks first, with the save prompt, whether to save it (EDITOR-121).
    fn is_dirty(&self) -> bool;

    /// Returns whether the names of the document in tabs and lists have the modified marker. This is so while it has unsaved changes, and also while a change
    /// that is not made yet is drawn in it (RENAME-011). Nothing else goes by it: closing and saving ask [`Self::is_dirty`].
    fn shows_modified_marker(&self) -> bool {
        self.is_dirty()
    }

    /// Returns whether a text that the view shows has unsaved changes, so that it is not a preview any more (DOCWELL-051). A view that shows the text of
    /// another document, whose changes are not its own, says so here. The document well asks while it changes, so the view must not read the well.
    fn shows_unsaved_text(&self) -> bool {
        self.is_dirty()
    }

    /// Returns what the document keeps nowhere else and [`Self::save`] does not write, in a few words such as "2 snapshots, 40 MB", or `None` when nothing
    /// would be lost. Closing the document and exiting ask first then, and an agent needs [`crate::DELETE_FILES`] to give it up (MEMPROF-100, MEMPROF-142).
    fn loss_on_closing(&self, _app: &App) -> Option<SharedString> {
        None
    }

    /// Asks in its own words before `view` closes, for a view whose changes are no edits of a file, such as a merge that is not accepted (MERGEEDITOR-064).
    /// Returns whether it could ask, and the view closes itself when it was told to. Returns `None` when it has no question of its own: then the document
    /// closes as every other one does.
    fn ask_before_closing(_view: &Entity<Self>, _app: &mut App) -> Option<Result<(), String>>
    where
        Self: Sized,
    {
        None
    }

    /// Changes the document as it has to be saved, such as by the coding conventions of its project, right before each time that the shell saves it, also to
    /// another file ([`Self::save_as`]). Returns `None` when it is ready to be saved, or the task that ends when it is; with a reason it is not saved. What the
    /// task changes, it changes on behalf of whoever ran the command, with [`crate::CommandDispatcher::run_for`]. The default changes nothing.
    fn prepare_save(&mut self, _context: &mut Context<'_, Self>) -> Option<Task<Result<(), String>>> {
        None
    }

    /// Starts saving the document, and returns the task that ends with the outcome, or why it failed.
    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>>;

    /// Starts saving the document as [`Self::save`] does, unless another program has changed its file. This is how the shell saves every document. Right before
    /// writing, in the background, the editor compares what the file holds with what it held when the document last read or wrote it, byte for byte. When that
    /// is something else and not the content with the fingerprint `decided` either, which the user has decided to replace, nothing is written, and the task
    /// ends with [`DocumentSave::ChangedOnDisk`] (OUTSIDE-040). A file that is gone is written again (OUTSIDE-031), and one that holds the document's text
    /// already counts as saved (OUTSIDE-025). The very last thing before writing is [`WritingStart::begin`] of `start`, because what an agent may do can be
    /// taken away until then (FILEOP-218). An editor whose document is no file that another program could change keeps the default.
    fn save_over(&mut self, _decided: Option<FileFingerprint>, start: WritingStart, context: &mut Context<'_, Self>) -> Task<Result<DocumentSave, String>> {
        if let Err(refusal) = start.begin() {
            return Task::ready(Err(refusal));
        }
        let saving = self.save(context);
        context.background_spawn(async move { saving.await.map(|()| DocumentSave::Saved) })
    }

    /// Starts writing the document's text to the file of `target`, in its encoding and with its line endings, and leaves its own file as it is (FILECMD-048).
    /// The task ends with what makes the document the one of the new file, which the shell calls together with everything else that follows the document: from
    /// then on the document has the new path, is a file document and has no unsaved changes but those made while it was written, its language is that of the
    /// new name, and its carets, its steps to undo and what is in view stay (FILECMD-049). An editor whose document has no text keeps the default.
    ///
    /// The editor takes a [`crate::WaitingAccess`] here and creates no folder. In the background it writes to [`crate::WaitingAccess::place_to_write`], and
    /// right before it puts the file there it asks [`crate::WaitingAccess::check_place`] again. It refuses a name that no ordinary file can have
    /// ([`rustide_platform::has_ordinary_file_name`]). What this returns an error for has changed no file and left none (FILECMD-052).
    fn save_as(&mut self, _target: SaveTarget, _context: &mut Context<'_, Self>) -> Task<Result<DocumentSaveAs, String>> {
        Task::ready(Err("it has no text that can be saved".to_owned()))
    }

    /// Records that saving may replace the content of the file with the fingerprint `fingerprint` from now on, and no other: the document has just taken it
    /// over, or the user has decided to keep the edits over it (OUTSIDE-023). An editor that keeps the default of [`Self::save_over`] keeps this one too.
    fn set_disk_content(&mut self, _fingerprint: FileFingerprint, _context: &mut Context<'_, Self>) {}

    /// Returns the fingerprint of the content that saving may replace: what the file held when the document last read or wrote it, or what was recorded with
    /// [`Self::set_disk_content`]. A file that still holds it has not changed (OUTSIDE-004). `None` when that is not known, as for an editor that keeps the
    /// default of [`Self::save_over`].
    fn disk_content(&self) -> Option<FileFingerprint> {
        None
    }

    /// Returns what automation shows about the document.
    fn state(&self, app: &App) -> Value;

    /// Tells whether the document is on screen from now on; until the first call it is not. The shell may say again what it said before. An editor that shows
    /// what a language service answered brings it up to date when the document is shown, and whenever [`crate::LanguageKnowledge`] changes until it is hidden
    /// (SYNTAX-083). Others keep the default.
    fn set_visibility(&mut self, _visibility: DocumentVisibility, _context: &mut Context<'_, Self>) {}

    /// Returns whether the document is still being read. An editor that reads its file in the background returns `true` until it has read it or failed
    /// to, and notifies its observers then: whoever opened the document to show a place in it waits for that, and shows the place when there is a caret.
    fn is_loading(&self) -> bool {
        false
    }

    /// Returns where the user is in the document: its carets, its selections and what is in view, or `None` when there is nothing to remember. While the
    /// document is being read or could not be read, this is the place that [`Self::put_place`] was given, so that it is not forgotten.
    fn place(&self) -> Option<DocumentPlace> {
        None
    }

    /// Puts the document at `place`, where it was when its solution was closed, as near as its text allows now: every number can be past the end of it. While
    /// the document is being read, the editor keeps the place and does this once it has the text. It is no jump: nothing is reported to the navigation history,
    /// and the document does not take the focus.
    fn put_place(&mut self, _place: DocumentPlace, _context: &mut Context<'_, Self>) {}

    /// Returns what a tab that is no file shows, told in words from which its feature opens it again when its solution is opened the next time, with where the
    /// user is in its text ([`crate::ReturningTab`], SOLSTATE-035). It is asked each time the open tabs are remembered, so it reads nothing. A file is
    /// remembered by its path, and a tab that keeps the default is not remembered.
    fn words(&self, _app: &App) -> Option<TabWords> {
        None
    }

    /// Returns whether the file was read and is none that this editor can show, such as one that is no text. A document that came back with its solution is
    /// closed then (SOLSTATE-023). A file that could not be read is not meant.
    fn is_not_showable(&self) -> bool {
        false
    }

    /// Returns where the document's path was found to lead when its file was read, or `None` until then. An editor that does not find it out keeps the default,
    /// and agents are then refused by the path's name only.
    fn destination(&self) -> Option<&PathDestination> {
        None
    }

    /// Returns whether the file was not read because it is closed to the agent that opened it. Opening it again then starts over, so that a person gets to see
    /// it.
    fn is_refused(&self) -> bool {
        false
    }

    /// Returns where the main caret is, or `None` while the document has no caret, such as while it loads.
    fn caret_position(&self) -> Option<TextPosition> {
        None
    }

    /// Puts a single caret at `position`, with no selection, and shows it (NAVHIST-030). It is not an edit, and the
    /// editor does not report it as a caret movement (NAVHIST-022, NAVHIST-032).
    fn go_to_position(&mut self, _position: TextPosition, _context: &mut Context<'_, Self>) {}

    /// Returns the text of `line` without its line break, or `None` when the document has no such line or no text.
    fn line_text(&self, _line: LineIndex) -> Option<String> {
        None
    }

    /// Returns the text as it is now, with the changes that are not saved, or `None` while the document has none, such as while it loads. It costs the same
    /// however long the text is.
    fn text_snapshot(&self) -> Option<TextSnapshot> {
        None
    }

    /// Returns the text as it is now with what saving it would need, so that a copy of it outlives a crash (RECOVER-001), or `None` while the document has
    /// none. It costs the same however long the text is. An editor that keeps the default has documents that a crash takes.
    fn unsaved_text(&self) -> Option<UnsavedText> {
        None
    }

    /// Returns what is selected at the main caret, which is empty when nothing is, or `None` while the document has no caret.
    fn selected_range(&self) -> Option<Range<TextPosition>> {
        self.caret_position().map(|position| position..position)
    }

    /// Makes `range` the only selection, with the caret at its end, and shows it, as [`Self::go_to_position`] does for a place. An editor that selects nothing
    /// puts its caret at the start of the range.
    fn select_range(&mut self, range: Range<TextPosition>, context: &mut Context<'_, Self>) {
        self.go_to_position(range.start, context);
    }

    /// Puts a single caret at `position` as [`Self::go_to_position`] does, and shows its line in the middle of the view, also when it was in view already: how
    /// going to a symbol shows the name that it goes to (GODEF-019). An editor that has no such view only goes there.
    fn go_to_position_in_middle(&mut self, position: TextPosition, context: &mut Context<'_, Self>) {
        self.go_to_position(position, context);
    }

    /// Returns the text of the document shown by `view` for features that mark it or put a box over it ([`crate::TextSurface`]), or `None` for an editor that
    /// shows none.
    fn text_surface(_view: &Entity<Self>) -> Option<TextSurfaceHandle>
    where
        Self: Sized,
    {
        None
    }

    /// Returns the texts that the view shows beside each other, when it shows several, the one with the keyboard first. Each can be searched by itself. A view
    /// with one text keeps the default and has [`Self::text_surface`].
    ///
    /// # Errors
    ///
    /// Returns why whoever asks right now cannot search them, such as [`crate::SEARCH_CLOSED_TO_AGENTS`].
    fn text_parts(&self, _app: &App) -> Result<Vec<TextPart>, String> {
        Ok(Vec::new())
    }

    /// Returns the view of an open file that this one shows beside something else, as a comparison does, so that features which mark texts or act at the caret
    /// find it as they find a tab ([`crate::DocumentWell::second_views`], [`crate::DocumentWell::active_view`]). Whether an agent may use it is asked of that
    /// view. A view that shows none keeps the default.
    fn second_view(&self, _app: &App) -> Option<SecondView> {
        None
    }

    /// Returns the document that the view shows a text of beside something else, as a comparison does, so that Undo, Redo and Save act on that document. A
    /// view that is the document itself, or shows none, keeps the default.
    fn shown_document(&self, _app: &App) -> Option<DocumentEntry> {
        None
    }

    /// Returns the view that this one holds as its main part beside something of its own, as a comparison stands beside the list of the files that can be
    /// compared (COMPARE-073). Commands and states that belong to such a view then find it in the active tab as if it had the tab for itself
    /// ([`crate::DocumentEntry::main_view`]). Whoever holds a view passes on what the shell asks a tab about it: [`Self::text_parts`], [`Self::second_view`],
    /// [`Self::shown_document`] and [`Self::set_visibility`]. A view that holds none keeps the default.
    fn held_view(&self, _app: &App) -> Option<AnyView> {
        None
    }

    /// Returns how many steps can be undone, or redone.
    fn step_count(&self, _direction: UndoDirection) -> usize {
        0
    }

    /// Returns what the steps at the positions `range` are called, the step undone or redone next at 0 (UNDOREDO-020); positions past the last step are left
    /// out.
    fn step_names(&self, _direction: UndoDirection, _range: Range<usize>) -> Vec<SharedString> {
        Vec::new()
    }

    /// Returns a number that differs each time the steps do, also when there are as many of them as before, as when typing goes on in the newest one. A list
    /// of steps that is open closes when it changes (UNDOREDO-028).
    fn step_version(&self) -> u64 {
        0
    }

    /// Undoes, or redoes, `count` steps at once, which leaves what taking them one by one leaves (UNDOREDO-035). The shell asks for no more steps than there
    /// are.
    ///
    /// # Errors
    ///
    /// Returns why the steps could not be taken.
    fn take_steps(&mut self, direction: UndoDirection, _count: usize, _context: &mut Context<'_, Self>) -> Result<(), String> {
        Err(format!("This document has nothing to {}.", direction.word().to_lowercase()))
    }

    /// Returns which steps stand at the positions `range`, the step undone or redone next at 0; positions past the last step are left out. Those that
    /// [`Self::change_text`] returned have to be among them for as long as the document has them.
    fn step_ids(&self, _direction: UndoDirection, _range: Range<usize>) -> Vec<StepId> {
        Vec::new()
    }

    /// Changes the text as `step` says, as one step of the document's history, and returns which one, or `None` when the text was that already. The carets and
    /// the selections stay at their text, and the document does not scroll. An editor that has no text to change keeps the default.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, such as that the text has another version by now.
    fn change_text(&mut self, _step: TextStep, _context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        Err("This document has no text that can be changed.".to_owned())
    }

    /// Returns the text with everything that follows it, for working out a change of many places in the background, or `None` when there is no text that can be
    /// changed.
    fn text_to_change(&self) -> Option<TextToChange> {
        None
    }

    /// Returns how the encoding of the document's file was found when it was opened, which counts for as long as it is open (ENCODING-006), or `None` when the
    /// editor does not remember it. Its file is then read as one that is opened now.
    fn encoding_detection(&self) -> Option<EncodingDetection> {
        None
    }

    /// Returns whether [`Self::put_change`] would take `change`, because the document has not changed since it was worked out.
    fn takes_change(&self, _change: &PreparedChange) -> bool {
        false
    }

    /// Puts `change` in place, as the step called `name`, like [`Self::change_text`].
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, such as that the document was edited since the change was worked out.
    fn put_change(&mut self, _change: PreparedChange, _name: SharedString, _context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        Err("This document has no text that can be changed.".to_owned())
    }

    /// Puts the text in place that the file has on the disk now, as one step of the document's history called "Load from Disk", which takes the encoding and
    /// the line breaks along in both directions. The document counts as saved then. Several of these with no edit between them are one step. Nothing else
    /// happens: the carets, the selections and what is in view stay at their text, the document does not take the focus, and it is no jump for the navigation
    /// history (specs/shell/changes-outside.md, OUTSIDE-011 to OUTSIDE-016). An editor that has no text keeps the default.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, such as that the document was edited since the text was read.
    fn take_from_disk(&mut self, _text: TextFromDisk, _context: &mut Context<'_, Self>) -> Result<(), String> {
        Err("This document has no text that can be changed.".to_owned())
    }

    /// Puts the text of a copy in place that a crash has left behind, as one step of the document's history, which takes the encoding and the line breaks along
    /// in both directions. The document has unsaved changes then, also when its text was the same. A document whose file could not be read gets the text as if
    /// it had been read. An editor that has no text keeps the default (RECOVER-042).
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, such as that the document was edited since the change was worked out.
    fn recover_text(&mut self, _text: RecoveredText, _context: &mut Context<'_, Self>) -> Result<(), String> {
        Err("This document has no text that can be changed.".to_owned())
    }

    /// Returns whether the document can go along when its file gets another name ([`Self::follow_rename`]). When it cannot, Rustide does not rename the file
    /// while the document is open. An editor that keeps the default cannot.
    fn can_follow_rename(&self) -> bool {
        false
    }

    /// Makes the document that of the file at `path`, which leads to `destination`: the file has just got this name and is otherwise as it was. The text with
    /// its unsaved changes stays, and so do the carets, the steps to undo, what is in view, and what saving may replace. The language is that of the new name.
    /// The document is not saved (FILEOP-078).
    fn follow_rename(&mut self, (_path, _destination): (PathBuf, PathDestination), _context: &mut Context<'_, Self>) {}

    /// Records that the document counts as changed although its text is still the text of its file, because the file is gone from the disk (OUTSIDE-030).
    /// Its text stays, and saving it writes the file again. An editor that has no text keeps the default.
    fn mark_file_missing(&mut self, _context: &mut Context<'_, Self>) {}

    /// Takes `change` back, which was made in the file before the document was opened, as if it were the last step of the document's history: it becomes the
    /// step called `name` that Redo makes next. The document counts as changed then. Returns which step it is.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed, such as that the document has steps of its own since.
    fn take_back_change(&mut self, _change: &ReversibleEdits, _name: SharedString, _context: &mut Context<'_, Self>) -> Result<StepId, String> {
        Err("This document has no text that can be changed.".to_owned())
    }
}
