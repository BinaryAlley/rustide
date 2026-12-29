//! The [`PlaceInDocument`] type: where in the text editor a paused program is (IMMEDIATE-034, VARIABLES-137).

use gpui::{App, Entity};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{DebugService, ExpressionService};

use crate::{EditorView, editor_of};

/// Which call of which pause is the current one. It differs as soon as the program runs on or another call is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentCall {
    /// The number of the pause.
    pause: u64,
    /// The place of the call among those of the paused thread, or `None` until the debugger has listed them.
    index: Option<usize>,
}

impl CurrentCall {
    /// Returns the current call that `debugger` tells, or `None` while the program is not paused.
    pub fn of(debugger: &DebugService) -> Option<Self> {
        debugger.paused_frames().map(|(pause, _)| Self { pause, index: debugger.current_frame_index() })
    }
}

/// A place in the text of an open document.
#[derive(Debug, Clone)]
pub struct PlaceInDocument {
    /// The editor of the document.
    pub editor: Entity<EditorView>,
    /// The place.
    pub offset: ByteOffset,
    /// The version of the text that the place is in.
    pub version: TextVersion,
}

impl PlaceInDocument {
    /// Returns where the statement of the current call is now, as `expressions` knows it.
    ///
    /// # Errors
    ///
    /// Returns why there is no such place, as a sentence: the call has no source, its document is not open in the text editor, or the statement was deleted.
    pub fn of_current_call(expressions: &ExpressionService, app: &App) -> Result<Self, String> {
        let place = expressions.place_of_current_call(app).map_err(|error| error.to_string())?;
        Ok(Self { editor: editor_of(&place.entry)?, offset: place.offset, version: place.text.version() })
    }
}
