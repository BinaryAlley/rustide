//! Going to a place in a file, such as the one that a message of the output, an entry of the Error List or a match of Find in Files names, and the commands of
//! the first two.

use std::{ops::Range, path::Path, rc::Rc};

use gpui::{App, Entity, Global, Subscription};
use rustide_commands::CommandError;
use rustide_text::{LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::{
    DocumentEntry, DocumentFocus, DocumentWell, NavigationService,
    document_commands::{activating, open_or_activate, with_plain_path},
    document_editors::main_document_well,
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

/// Which end of a place that is selected the caret is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaretEnd {
    /// Its end, as for the place of a message, an entry or a match.
    End,
    /// Its start, as for the name of a symbol (GODEF-002).
    Start,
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
    go_to_place(documents, path, place, DocumentFocus::Moves, app)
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

/// Opens the file at `path` as [`open_at_place`] does, with `name` selected and the caret at its start: how going to a symbol leaves the name that it goes to
/// (GODEF-002). An empty name puts the caret there.
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub fn open_at_name(documents: &Entity<DocumentWell>, path: &Path, name: Range<SourcePosition>, app: &mut App) -> Result<(), String> {
    go_to(documents, path, Some(name), CaretEnd::Start, DocumentFocus::Moves, app)
}

/// Opens the file at `path` at `place` as [`open_at_place`] does, with the focus as `focus` says: it can stay in the list in which the user goes from one place
/// to the next (FINDFILES-034).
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
    go_to(documents, path, place, CaretEnd::End, focus, app)
}

/// Opens the file at `path` at `place` as [`go_to_place`] does, with the caret at the end of the place that `caret` names.
fn go_to(
    documents: &Entity<DocumentWell>,
    path: &Path,
    place: Option<Range<SourcePosition>>,
    caret: CaretEnd,
    focus: DocumentFocus,
    app: &mut App,
) -> Result<(), String> {
    with_plain_path(documents, path, app, move |well, plain, path_app| {
        activating(path_app, |open_app| {
            open_or_activate(well, plain.to_path_buf(), focus, open_app)?;
            open_app.set_global(PlaceToShow::default());
            if let (Some(place), Some(entry)) = (place, well.read(open_app).find(plain).cloned()) {
                show_place(well, &entry, place, caret, open_app);
            }
            Ok(())
        })
    })
}

/// Selects `place` in the document of `entry` with the caret at the end that `caret` names, now or once it has loaded. A document that could not be loaded
/// has no caret, and the place is given up, so that loading it later moves nothing. So it is when the document is closed first: what waits looks for it in
/// `documents` and does not keep it.
fn show_place(documents: &Entity<DocumentWell>, entry: &DocumentEntry, place: Range<SourcePosition>, caret: CaretEnd, app: &mut App) {
    if !entry.is_loading(app) {
        select_place(entry, &place, caret, app);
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
            if let Some(reached) = still_open.and_then(|loaded| select_place(&loaded, &place, caret, observer_app)) {
                NavigationService::update_document_place(observer_app, &path, reached);
            }
        }),
    );
    app.set_global(PlaceToShow { _subscription: Some(subscription) });
}

/// Selects `place` in the document of `entry`, with the caret at the end of it that `caret` names, and returns where the caret is then, or `None` when the
/// document has no caret.
fn select_place(entry: &DocumentEntry, place: &Range<SourcePosition>, caret: CaretEnd, app: &mut App) -> Option<TextPosition> {
    entry.caret_position(app)?;
    let selected = place_in_document(entry, place, app);
    if place.is_empty() {
        entry.go_to_position(selected.start, app);
    } else {
        match caret {
            CaretEnd::End => entry.select_range(selected, app),
            CaretEnd::Start => entry.select_range_from_end(selected, app),
        }
    }
    entry.caret_position(app)
}

/// Returns `place` as positions in the text of the document of `entry`, such as to see whether it is still selected after [`go_to_place`].
pub fn place_in_document(entry: &DocumentEntry, place: &Range<SourcePosition>, app: &App) -> Range<TextPosition> {
    text_position(entry, place.start, app)..text_position(entry, place.end, app)
}

/// Returns `position`, whose column counts UTF-16 units, as a position in the text of the document of `entry`. Without a column it is the start of the line.
fn text_position(entry: &DocumentEntry, position: SourcePosition, app: &App) -> TextPosition {
    let line = LineIndex::new(index(position.line));
    let text = entry.line_text(line, app).unwrap_or_default();
    TextPosition::new(line, TextSnapshot::new(&text, TextVersion::default()).offset_of_utf16(position.column.map_or(0, index)))
}

/// Returns the index, counted from 0, of the line or column `number`, counted from 1.
fn index(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1)
}
