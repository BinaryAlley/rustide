//! The [`PausePlaces`] type: where in the open documents a paused program is (IMMEDIATE-034).

use std::{collections::BTreeMap, path::Path};

use gpui::{App, Entity, EntityId};
use rustide_editor_view::{EditorView, editor_of};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{DebugService, main_document_well, open_document};
use rustide_workspace::SourcePosition;

/// Which call of which pause is the current one. It differs as soon as the program runs on or another call is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CurrentCall {
    /// The number of the pause.
    pause: u64,
    /// The place of the call among those of the paused thread, or `None` until the debugger has listed them.
    index: Option<usize>,
}

impl CurrentCall {
    /// Returns the current call that `debugger` tells, or `None` while the program is not paused.
    pub(crate) fn of(debugger: &DebugService) -> Option<Self> {
        debugger.paused_frames().map(|(pause, _)| Self { pause, index: debugger.current_frame_index() })
    }
}

/// A place in the text of an open document.
#[derive(Debug, Clone)]
pub(crate) struct PlaceInDocument {
    /// The editor of the document.
    pub(crate) editor: Entity<EditorView>,
    /// The place.
    pub(crate) offset: ByteOffset,
    /// The version of the text that the place is in.
    pub(crate) version: TextVersion,
}

/// The texts that the open documents had when the program paused. The debugger tells its lines and columns in those, whatever is typed in the documents
/// afterwards.
#[derive(Debug, Default)]
pub(crate) struct PausePlaces {
    /// The number of the pause that the texts are of.
    pause: Option<u64>,
    /// The text of each document, by its view. A document that was opened or read during the pause has the text that it had first.
    texts: BTreeMap<EntityId, TextSnapshot>,
}

impl PausePlaces {
    /// Takes the texts of the documents that have none yet for the pause of `debugger`, and forgets those of another pause. This runs whenever the session or
    /// the open documents change, and costs a glance at the list of documents then.
    pub(crate) fn follow(&mut self, debugger: &DebugService, app: &App) {
        let pause = debugger.paused_frames().map(|(number, _)| number);
        if self.pause != pause {
            *self = Self { pause, texts: BTreeMap::new() };
        }
        if pause.is_none() {
            return;
        }
        let Some(documents) = main_document_well(app) else { return };
        for entry in documents.read(app).documents() {
            let view = entry.view().entity_id();
            if !self.texts.contains_key(&view)
                && !entry.is_loading(app)
                && let Some(text) = entry.text_snapshot(app)
            {
                self.texts.insert(view, text);
            }
        }
    }

    /// Returns where the current call of `debugger` is, in the text that its document had when the program paused.
    ///
    /// # Errors
    ///
    /// Returns why there is no such place, as a sentence: the call has no source, or its document is not open in the text editor.
    pub(crate) fn of_current_call(&self, debugger: &DebugService, app: &App) -> Result<PlaceInDocument, String> {
        let frame = debugger.current_frame().ok_or_else(|| "The debugger has not told yet where the program has paused.".to_owned())?;
        let source = frame.source.as_ref().filter(|source| !source.path.is_empty() && frame.line > 0);
        let source = source.ok_or_else(|| "The debugger knows no source of the current call, so it is not known which names there are.".to_owned())?;
        let entry = open_document(app, Path::new(&source.path))
            .ok_or_else(|| "The source file of the current call is not open, so it is not known which names there are.".to_owned())?;
        let editor = editor_of(&entry)?;
        let text = self.texts.get(&editor.entity_id()).ok_or_else(|| "The source file of the current call is still being read.".to_owned())?;
        let position = SourcePosition { line: frame.line, column: (frame.column > 0).then_some(frame.column) };
        let offset =
            position.offset_in(text).ok_or_else(|| "The source file of the current call does not have the line that the debugger tells.".to_owned())?;
        Ok(PlaceInDocument { editor, offset, version: text.version() })
    }
}
