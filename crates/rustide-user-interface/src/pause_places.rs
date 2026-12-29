//! The [`PausePlaces`] type: where in the open documents a paused program is (EXPREAD-010, IMMEDIATE-034, VARIABLES-137).

use std::{collections::BTreeMap, path::Path};

use gpui::{App, EntityId};
use rustide_debug_adapter::CallFrame;
use rustide_text::{Bias, ByteOffset, TextSnapshot};
use rustide_workspace::SourcePosition;

use crate::{DebugService, DocumentEntry, PausePlaceError, main_document_well, open_document};

/// Where the statement of a call is in the text of an open document as it is now.
#[derive(Debug, Clone)]
pub struct PausePlace {
    /// The document.
    pub entry: DocumentEntry,
    /// The place where the statement begins.
    pub offset: ByteOffset,
    /// The text that the place is in.
    pub text: TextSnapshot,
}

/// The texts that the open documents had when the program paused. The debugger tells its lines and columns in those, whatever is typed in the documents
/// afterwards, so a place that it tells is looked up there and mapped to the text of now (AGENTS.md rule 25).
#[derive(Debug, Default)]
pub(crate) struct PausePlaces {
    /// The number of the pause that the texts are of.
    pause: Option<u64>,
    /// The text of each document, by its view. A document that was opened or read during the pause has the text that it had first.
    texts: BTreeMap<EntityId, TextSnapshot>,
}

impl PausePlaces {
    /// Takes the texts of the documents that have none yet for the pause of `debugger`, and forgets those of another pause. This runs whenever the session or
    /// the open documents change, and costs a glance at the list of documents then. Returns whether it is another pause than before, or none any more.
    pub(crate) fn follow(&mut self, debugger: &DebugService, app: &App) -> bool {
        let pause = debugger.paused_frames().map(|(number, _)| number);
        let is_other_pause = self.pause != pause;
        if is_other_pause {
            *self = Self { pause, texts: BTreeMap::new() };
        }
        let Some(documents) = main_document_well(app).filter(|_| pause.is_some()) else { return is_other_pause };
        for entry in documents.read(app).documents() {
            let view = entry.view().entity_id();
            if !self.texts.contains_key(&view)
                && !entry.is_loading(app)
                && let Some(text) = entry.text_snapshot(app)
            {
                self.texts.insert(view, text);
            }
        }
        is_other_pause
    }

    /// Returns where the statement of `frame`, a call of the pause that `debugger` is in, is now.
    ///
    /// # Errors
    ///
    /// Returns a [`PausePlaceError`] when there is no such place, among them [`PausePlaceError::Deleted`] when nothing is left of the statement.
    pub(crate) fn of_frame(&self, frame: &CallFrame, debugger: &DebugService, app: &App) -> Result<PausePlace, PausePlaceError> {
        let source = frame.source.as_ref().filter(|source| !source.path.is_empty() && frame.line > 0).ok_or(PausePlaceError::NoSource)?;
        let entry = open_document(app, Path::new(&source.path)).ok_or(PausePlaceError::NotOpen)?;
        let now = entry.text_snapshot(app).filter(|_| !entry.is_loading(app)).ok_or(PausePlaceError::StillRead)?;
        let is_of_this_pause = self.pause == debugger.paused_frames().map(|(number, _)| number);
        // A text that was not taken yet is as it was when the program paused.
        let then = self.texts.get(&entry.view().entity_id()).filter(|_| is_of_this_pause).unwrap_or(&now);
        let position = |line: u32, column: u32| SourcePosition { line, column: (column > 0).then_some(column) };
        let start = position(frame.line, frame.column).offset_in(then).ok_or(PausePlaceError::NoSuchLine)?;
        if then.version() == now.version() {
            return Ok(PausePlace { entry, offset: start, text: now });
        }
        let told_end = (frame.end_line > 0 && frame.end_column > 0).then(|| position(frame.end_line, frame.end_column).offset_in(then)).flatten();
        let end = told_end.filter(|end| *end > start).or_else(|| then.line_end(then.line_of(start))).unwrap_or(start);
        // What is asked here is told to nobody, so it does not matter who may use the document.
        let surface = entry.surface_to_map().ok_or(PausePlaceError::Deleted)?;
        let map = |offset: ByteOffset, bias: Bias| surface.map_offset(offset, then.version(), bias, app).ok_or(PausePlaceError::Deleted);
        let offset = map(start, Bias::Right)?;
        if end > start && map(end, Bias::Left)? <= offset {
            return Err(PausePlaceError::Deleted);
        }
        Ok(PausePlace { entry, offset, text: now })
    }
}
