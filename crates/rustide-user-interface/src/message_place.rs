//! Going to a place in a file, such as the one that a message of the output, an entry of the Error List or a match of Find in Files names, and the commands of
//! the first two.

use std::{ops::Range, path::Path, rc::Rc};

use gpui::{App, Entity, Global, Subscription};
use rustide_commands::CommandError;
use rustide_text::{ByteOffset, LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::{
    DocumentEntry, DocumentFocus, DocumentWell, NavigationService, OpenedAs, SettingsRegistry,
    document_commands::{activating, open_or_activate, with_plain_path},
    document_editors::main_document_well,
    document_well_settings::{OPEN_NEW_FILES_AS_PREVIEW, PREVIEW_FILES_IN_FIND_RESULTS},
    error_list_commands::register_error_list_commands,
    output_commands::register_output_commands,
};

/// Waits for the document that was opened last to show a place in it, until it has loaded or failed to.
#[derive(Debug, Default)]
struct PlaceToShow {
    /// Keeps the document observed.
    _subscription: Option<Subscription>,
}

impl Global for PlaceToShow {}

/// What is gone to in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Destination {
    /// A place that is selected, with the caret at its end, as the place of a message, an entry or a match is.
    Place(Range<SourcePosition>),
    /// The position before the name of a symbol: the caret stands there, in the middle of the view, and nothing is selected (GODEF-002, GODEF-019).
    Name(SourcePosition),
}

/// Registers the commands of the outputs and of the Error List. What they open is opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or settings is already registered.
pub(crate) fn register_message_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    register_output_commands(app, documents)?;
    register_error_list_commands(app, documents)
}

/// Opens the file at `path`, or brings it to the front when it is open, with `place` selected if there is one, and records the jump (OUTPUT-050, ERRORLIST-026,
/// BUILDBASE-005, FINDFILES-034). An empty place puts the caret there. While the document loads, the selection follows as soon as it has.
///
/// Every feature that goes to a place in a file uses this, so that all do it in the same way.
///
/// Nothing asks whether the file is there: the document of one that cannot be read opens too, says why in its place, and has no caret to move (OUTPUT-052).
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub fn open_at_place(documents: &Entity<DocumentWell>, path: &Path, place: Option<Range<SourcePosition>>, app: &mut App) -> Result<(), String> {
    go_to(documents, path, place.map(Destination::Place), OpenedAs::Ordinary, DocumentFocus::Moves, app)
}

/// Opens `path` at `place` in the main window's document well, as [`open_at_place`] does (INHERIT-013).
///
/// # Errors
///
/// Returns why nothing was opened: no document well is set up, the path is not absolute, or no editor can open it.
pub fn open_main_at_place(path: &Path, place: Option<Range<SourcePosition>>, app: &mut App) -> Result<(), String> {
    let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
    open_at_place(&documents, path, place, app)
}

/// Opens the file at `path` as [`open_at_place`] does, with the caret before the first character of `name`, nothing selected and the line of the name in the
/// middle of the view: how going to a symbol leaves the name that it goes to (GODEF-002, GODEF-019). A file that is not open opens as a preview (DOCWELL-052).
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub fn open_at_name(documents: &Entity<DocumentWell>, path: &Path, name: Range<SourcePosition>, app: &mut App) -> Result<(), String> {
    go_to(documents, path, Some(Destination::Name(name.start)), OpenedAs::Preview, DocumentFocus::Moves, app)
}

/// Opens the file at `path` as [`open_at_name`] does, with the caret before the name that begins at `start` and the focus as `focus` says: it can stay in the
/// list in which the user goes from one name to the next (FINDREF-013), and a file that is not open opens as a preview then (DOCWELL-052).
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub fn go_to_name(documents: &Entity<DocumentWell>, path: &Path, start: SourcePosition, focus: DocumentFocus, app: &mut App) -> Result<(), String> {
    go_to(documents, path, Some(Destination::Name(start)), opened_from_list(focus, app), focus, app)
}

/// Opens the file at `path` at `place` as [`open_at_place`] does, with the focus as `focus` says: it can stay in the list in which the user goes from one place
/// to the next (FINDFILES-034), and a file that is not open opens as a preview then (DOCWELL-052).
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub fn go_to_place(
    documents: &Entity<DocumentWell>,
    path: &Path,
    place: Option<Range<SourcePosition>>,
    focus: DocumentFocus,
    app: &mut App,
) -> Result<(), String> {
    go_to(documents, path, place.map(Destination::Place), opened_from_list(focus, app), focus, app)
}

/// Shows the file at `path` in the main window's document well while the focus stays where it is: in the preview tab, or in the tab that it has already. Where
/// previews are switched off nothing is shown, so that going through a list of files leaves no tabs (SETOOL-014, DOCWELL-053).
///
/// # Errors
///
/// Returns why nothing was shown: no document well is set up, the path is not absolute, or no editor can open it.
pub fn show_in_preview(path: &Path, app: &mut App) -> Result<(), String> {
    if !SettingsRegistry::get(app, &OPEN_NEW_FILES_AS_PREVIEW) {
        return Ok(());
    }
    let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
    // Not through `activating`: nobody went anywhere, so no place is recorded (NAVHIST-024).
    with_plain_path(&documents, path, app, |well, plain, open_app| {
        open_or_activate(well, plain.to_path_buf(), OpenedAs::Preview, DocumentFocus::Stays, open_app)?;
        open_app.set_global(PlaceToShow::default());
        Ok(())
    })
}

/// Returns how a file opens from a list of results: as a preview while the focus stays in the list, unless the setting says otherwise (DOCWELL-053).
fn opened_from_list(focus: DocumentFocus, app: &App) -> OpenedAs {
    match focus {
        DocumentFocus::Stays if SettingsRegistry::get(app, &PREVIEW_FILES_IN_FIND_RESULTS) => OpenedAs::Preview,
        DocumentFocus::Stays | DocumentFocus::Moves => OpenedAs::Ordinary,
    }
}

/// Opens the file at `path` as `opened_as` says, with the focus as `focus` says, and goes to `destination` in it.
fn go_to(
    documents: &Entity<DocumentWell>,
    path: &Path,
    destination: Option<Destination>,
    opened_as: OpenedAs,
    focus: DocumentFocus,
    app: &mut App,
) -> Result<(), String> {
    with_plain_path(documents, path, app, move |well, plain, path_app| {
        activating(path_app, |open_app| {
            open_or_activate(well, plain.to_path_buf(), opened_as, focus, open_app)?;
            open_app.set_global(PlaceToShow::default());
            if let (Some(destination), Some(entry)) = (destination, well.read(open_app).find(plain).cloned()) {
                show_destination(well, &entry, destination, open_app);
            }
            Ok(())
        })
    })
}

/// Goes to `destination` in the document of `entry`, now or once it has loaded. A document that could not be loaded has no caret, and the destination is given
/// up, so that loading it later moves nothing. So it is when the document is closed first: what waits looks for it in `documents` and does not keep it.
fn show_destination(documents: &Entity<DocumentWell>, entry: &DocumentEntry, destination: Destination, app: &mut App) {
    if !entry.is_loading(app) {
        reach(entry, &destination, app);
        return;
    }
    let well = documents.clone();
    let path = entry.path().to_path_buf();
    let view = entry.view().entity_id();
    let subscription = entry.observe(
        app,
        Rc::new(move |observer_app| {
            let still_open = well.read(observer_app).find(&path).filter(|found| found.view().entity_id() == view).cloned();
            if still_open.as_ref().is_some_and(|loading| loading.is_loading(observer_app)) {
                return;
            }
            observer_app.set_global(PlaceToShow::default());
            if let Some(reached) = still_open.and_then(|loaded| reach(&loaded, &destination, observer_app)) {
                NavigationService::update_document_place(observer_app, &path, reached);
            }
        }),
    );
    app.set_global(PlaceToShow { _subscription: Some(subscription) });
}

/// Goes to `destination` in the document of `entry`, and returns where the caret is then, or `None` when the document has no caret. Of an empty place nothing
/// is selected.
fn reach(entry: &DocumentEntry, destination: &Destination, app: &mut App) -> Option<TextPosition> {
    entry.caret_position(app)?;
    match destination {
        Destination::Place(place) => {
            let selected = place_in_document(entry, place, app);
            if place.is_empty() {
                entry.go_to_position(selected.start, app);
            } else {
                entry.select_range(selected, app);
            }
        }
        Destination::Name(start) => entry.go_to_position_in_middle(text_position(entry, *start, app), app),
    }
    entry.caret_position(app)
}

/// Returns `place` as positions in the text of the document of `entry`, such as to see whether it is still selected after [`go_to_place`].
pub fn place_in_document(entry: &DocumentEntry, place: &Range<SourcePosition>, app: &App) -> Range<TextPosition> {
    text_position(entry, place.start, app)..text_position(entry, place.end, app)
}

/// Returns `position`, whose column counts UTF-16 units, as a position in the text of the document of `entry`. Without a column it is the start of the line.
/// When the text has fewer lines by now, it is the end of the text (BOOKMARK-023).
fn text_position(entry: &DocumentEntry, position: SourcePosition, app: &App) -> TextPosition {
    let line = LineIndex::new(index(position.line));
    let Some(text) = entry.line_text(line, app) else {
        return entry.text_snapshot(app).map_or_else(|| TextPosition::new(line, ByteOffset::default()), |whole| whole.position_of(whole.length()));
    };
    TextPosition::new(line, TextSnapshot::new(&text, TextVersion::default()).offset_of_utf16(position.column.map_or(0, index)))
}

/// Returns the index, counted from 0, of the line or column `number`, counted from 1.
fn index(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1)
}
