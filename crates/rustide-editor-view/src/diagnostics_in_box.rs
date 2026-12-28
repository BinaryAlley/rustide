//! The errors, warnings and messages in the box about the symbol under the pointer or at the caret (DIAG-030 to DIAG-033).

use std::ops::Range;

use gpui::Context;
use rustide_language::{DescriptionPart, Diagnostic, InformationSection, InformationSectionKind, SymbolInformation};
use rustide_text::ByteOffset;

use crate::{EditorView, diagnostic_lines::diagnostics_at};

/// How many diagnostics the box shows at most (DIAG-033).
const MAX_DIAGNOSTICS: usize = 10;

/// How many characters of a message the box shows at most (DIAG-033).
const MAX_MESSAGE_LENGTH: usize = 1_000;

impl EditorView {
    /// Puts the diagnostics at the place asked about into the box, which opens it when there are any (DIAG-031).
    pub(crate) fn show_diagnostics_in_box(&mut self, context: &mut Context<'_, Self>) {
        let there = self.diagnostics_asked_for();
        let ids = there.iter().flat_map(|found| &found.sections).filter_map(id_of);
        self.information.linked_ids = ids.filter(|id| self.help_address(id).is_some()).map(ToOwned::to_owned).collect();
        if self.information.diagnostics != there {
            self.information.diagnostics = there;
            context.notify();
        }
    }

    /// Takes the box away when an answer has changed the diagnostics at its place (DIAG-032), and opens it when none is open where the pointer has rested or
    /// the command has asked, and the answer has found some there (DIAG-031).
    pub(crate) fn follow_diagnostics_in_box(&mut self, context: &mut Context<'_, Self>) {
        if self.information.is_open() {
            if self.information.value.is_none() && self.information.diagnostics != self.diagnostics_asked_for() {
                self.close_information(context);
            }
        } else if self.information.waits_for_diagnostics {
            self.follow_information(context);
            self.show_diagnostics_in_box(context);
        }
    }

    /// Returns the character at `offset`, or for the caret when `is_caret` the place itself, when a diagnostic has its line there.
    pub(crate) fn text_with_diagnostics(&self, offset: ByteOffset, is_caret: bool) -> Option<Range<ByteOffset>> {
        let model = self.model()?;
        if diagnostics_at(model, offset, is_caret).is_empty() {
            return None;
        }
        let snapshot = model.snapshot();
        let is_at_end = snapshot.line_end(snapshot.line_of(offset)) == Some(offset);
        let length = if is_at_end { 0 } else { snapshot.chars_after(offset).next().map_or(0, char::len_utf8) };
        Some(offset..ByteOffset::new(offset.get().saturating_add(length)))
    }

    /// Returns the place that the open box at the pointer is about when it tells what is wrong there, and `None` for the box of a command (QUICKACT-005).
    pub(crate) fn marked_place_of_pointer(&self) -> Option<ByteOffset> {
        let tells_marks = self.information.diagnostics.is_some() && self.information.value.is_none();
        self.place_asked_about().filter(|(_, is_of_command)| tells_marks && !is_of_command).map(|(position, _)| position)
    }

    /// Returns what the box tells of the diagnostics at the place asked about, or `None` when there are none.
    fn diagnostics_asked_for(&self) -> Option<SymbolInformation> {
        let (offset, is_caret) = self.place_asked_about()?;
        let mut there = diagnostics_at(self.model()?, offset, is_caret);
        there.truncate(MAX_DIAGNOSTICS);
        let length = |diagnostic: &&Diagnostic| diagnostic.range.end.get().saturating_sub(diagnostic.range.start.get());
        let range = there.iter().copied().min_by_key(length)?.range.clone();
        Some(SymbolInformation { range, kind: None, accessibility: None, sections: there.into_iter().map(section_of).collect() })
    }
}

/// Returns the id of the diagnostic that `section` is about, which is its first part, or `None` for a section about something else.
pub(crate) fn id_of(section: &InformationSection) -> Option<&str> {
    section.parts.first().filter(|_| section.kind == InformationSectionKind::Diagnostic).map(|part| part.text.as_str())
}

/// Returns the section of the box about `diagnostic`: its id and, as another part, its message, which is cut when it is long.
fn section_of(diagnostic: &Diagnostic) -> InformationSection {
    let message = &diagnostic.message;
    let (shown, cut) = message.char_indices().nth(MAX_MESSAGE_LENGTH).map_or((&**message, ""), |(end, _)| (message.get(..end).unwrap_or_default(), "…"));
    let parts = [diagnostic.id.to_string(), format!(": {shown}{cut}")];
    InformationSection {
        kind: InformationSectionKind::Diagnostic,
        parts: parts.into_iter().map(|text| DescriptionPart { text, classification: None }).collect(),
    }
}
