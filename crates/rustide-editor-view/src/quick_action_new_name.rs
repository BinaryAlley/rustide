//! The box of rename at a name that a quick action has just made, such as that of an extracted method (specs/editor/quick-actions.md, QUICKACT-028).

use gpui::Context;
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_editor::Selection;
use rustide_language::{ChangedFile, RenameTarget, Utf16Place};
use rustide_platform::is_same_path;
use rustide_text::TextSnapshot;

use crate::{EditorView, quick_action_application::ChosenAction, rename::check_solution, rename_options::with_kept_options};

/// A name that a quick action makes in the document in which it was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MadeName {
    /// Where it begins in the text after the change, in UTF-16 code units.
    position: usize,
    /// How long that text is, in UTF-16 code units.
    text_length: usize,
}

/// Returns how many UTF-16 code units `text` has.
fn length_of(text: &TextSnapshot) -> usize {
    text.utf16_of(text.length())
}

impl EditorView {
    /// Returns the name that `chosen` makes in this document with its changes of `files`, before these are made. There is none for an agent, which has not
    /// asked for a box.
    pub(crate) fn made_name(&self, chosen: &ChosenAction, files: &[ChangedFile]) -> Option<MadeName> {
        let name = chosen.new_name.as_ref().filter(|name| chosen.origin == CommandOrigin::User && is_same_path(&name.path, self.file_path()))?;
        let own = files.iter().find(|file| file.path == name.path)?;
        let units = |place: Utf16Place| usize::try_from(place.get()).unwrap_or(usize::MAX);
        let text_length = own.edits.iter().fold(length_of(&self.model()?.snapshot()), |length, edit| {
            let replaced = units(edit.range.end).saturating_sub(units(edit.range.start));
            length.saturating_sub(replaced).saturating_add(edit.text.encode_utf16().count())
        });
        Some(MadeName { position: units(name.position), text_length })
    }

    /// Puts the caret to the start of `made`, which is there now, and opens the box of rename for it. When that cannot be, the name stays as it is; the action
    /// has not failed.
    pub(crate) fn rename_made_name(&mut self, made: MadeName, context: &mut Context<'_, Self>) {
        // Somebody can have typed since.
        let snapshot = self.model().map(rustide_editor::EditorModel::snapshot).filter(|snapshot| length_of(snapshot) == made.text_length);
        let Some(snapshot) = snapshot.filter(|_| self.can_rename() && check_solution(context).is_ok()) else {
            tracing::debug!("the name that a quick action made cannot be renamed now");
            return;
        };
        let position = snapshot.offset_of_utf16(made.position);
        if let Ok(model) = self.model_mut() {
            model.set_selection(Selection::caret(position));
        }
        let target = with_kept_options(RenameTarget { position, ..RenameTarget::default() }, &CommandArguments::default(), context);
        if let Err(reason) = self.open_rename_box(target, true, context) {
            tracing::debug!(%reason, "no box opens for the name that a quick action made");
        }
        context.notify();
    }
}
