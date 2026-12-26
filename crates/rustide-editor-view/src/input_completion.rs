//! Completing a text that is in no document at a place of the editor's document (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-034).

use rustide_language::{CompletionItemId, CompletionTrigger, PendingCompletion, PendingDescription};
use rustide_text::{Bias, ByteOffset, TextSnapshot, TextVersion};

use crate::EditorView;

impl EditorView {
    /// Asks the language service of the document for the completion list at `caret` in `input`, as if that stood at `place`, a position in the text at
    /// `version`. The place goes with the text that was there, and the request is for the text as it is now.
    ///
    /// # Errors
    ///
    /// Returns why no list can be asked for: the file is not open, `version` is none that its text had, or no language service gives completions for it.
    pub fn complete_input(
        &mut self,
        (place, version): (ByteOffset, TextVersion),
        input: &TextSnapshot,
        caret: ByteOffset,
        trigger: CompletionTrigger,
    ) -> Result<PendingCompletion, String> {
        let model = self.model().ok_or_else(|| format!("{} is not open.", self.file_path().display()))?;
        let snapshot = model.snapshot();
        let current_place = model.map_offset(place, version, Bias::Right).map_err(|error| error.to_string())?;
        let document = self.language_document().ok_or_else(|| "No language service gives completions for this file.".to_owned())?;
        Ok(document.complete_input(&snapshot, current_place, input, caret, trigger))
    }

    /// Asks the language service of the document to describe the item `item` of the list that it gave last, or returns `None` for a file that none serves.
    pub fn describe_completion_item(&mut self, item: CompletionItemId) -> Option<PendingDescription> {
        self.language_document().map(|document| document.describe_completion(item))
    }
}
