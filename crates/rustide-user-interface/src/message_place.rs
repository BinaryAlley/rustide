//! Going from a message of the output, or an entry of the Error List, to the place it names, and the commands of both.

use std::{path::Path, rc::Rc};

use gpui::{App, Entity, Global, Subscription};
use rustide_commands::CommandError;
use rustide_text::{LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_workspace::SourcePosition;

use crate::{
    DocumentEntry, DocumentWell, NavigationService,
    document_commands::{activating, open_or_activate, with_plain_path},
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

/// Registers the commands of the outputs and of the Error List. What they open is opened in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or settings is already registered.
pub(crate) fn register_message_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    register_output_commands(app, documents)?;
    register_error_list_commands(app, documents)
}

/// Opens the file at `path`, or brings it to the front when it is open, with the caret at `position` if there is one, and records the jump (OUTPUT-050,
/// ERRORLIST-026, BUILDBASE-005). While the document loads, the caret follows as soon as it has.
///
/// Nothing asks whether the file is there: the document of one that cannot be read opens too, says why in its place, and has no caret to move (OUTPUT-052).
///
/// # Errors
///
/// Returns why nothing was opened: the path is not absolute, or no editor can open it.
pub(crate) fn open_at_place(documents: &Entity<DocumentWell>, path: &Path, position: Option<SourcePosition>, app: &mut App) -> Result<(), String> {
    with_plain_path(documents, path, app, move |well, plain, path_app| {
        activating(path_app, |open_app| {
            open_or_activate(well, plain.to_path_buf(), open_app)?;
            open_app.set_global(PlaceToShow::default());
            if let (Some(position), Some(entry)) = (position, well.read(open_app).find(plain).cloned()) {
                show_place(well, &entry, position, open_app);
            }
            Ok(())
        })
    })
}

/// Puts the caret of the document of `entry` at `position`, now or once it has loaded. A document that could not be loaded has no caret, and the place is
/// given up, so that loading it later moves nothing. So it is when the document is closed first: what waits looks for it in `documents` and does not keep it.
fn show_place(documents: &Entity<DocumentWell>, entry: &DocumentEntry, position: SourcePosition, app: &mut App) {
    if !entry.is_loading(app) {
        move_caret(entry, position, app);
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
            if let Some(reached) = still_open.and_then(|loaded| move_caret(&loaded, position, observer_app)) {
                NavigationService::update_document_place(observer_app, &path, reached);
            }
        }),
    );
    app.set_global(PlaceToShow { _subscription: Some(subscription) });
}

/// Puts the caret of the document of `entry` at `position` and returns where that is in its text, or `None` when the document has no caret.
fn move_caret(entry: &DocumentEntry, position: SourcePosition, app: &mut App) -> Option<TextPosition> {
    entry.caret_position(app)?;
    let reached = text_position(entry, position, app);
    entry.go_to_position(reached, app);
    Some(reached)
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
