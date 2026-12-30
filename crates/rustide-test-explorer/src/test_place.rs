//! The [`TestPlace`] and [`CaretPlace`] types.

use std::{path::PathBuf, sync::Arc};

use gpui::App;
use rustide_editor::StructureProvider;
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::active_document;

/// What the command says when the active document has no text or no caret in it.
const NO_TEXT: &str = "The active document shows no text to run tests from.";

/// A place in a source file, as the tests are asked for it (TESTEXP-031): the file, the type around the place and the method around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TestPlace {
    /// The file.
    pub(crate) file: PathBuf,
    /// The full name of the innermost type around the place: its namespace, the types it is in and its name, with dots between them and without type
    /// parameters. `None` outside of every type, and when nobody knows the types of the file.
    pub(crate) type_name: Option<String>,
    /// The name of the method around the place, without type parameters. `None` outside of every method.
    pub(crate) method_name: Option<String>,
}

/// The caret of a document with the text it is in, taken on the UI thread so that the declarations around it can be looked for on another
/// (AGENTS.md rule 24).
pub(crate) struct CaretPlace {
    /// The file of the document.
    pub(crate) file: PathBuf,
    /// The text of the document as it was when the caret was taken.
    pub(crate) text: TextSnapshot,
    /// Where the caret is in that text.
    pub(crate) caret: ByteOffset,
    /// What knows the declarations of the text, or `None` when nothing does.
    pub(crate) structure: Option<Arc<dyn StructureProvider>>,
}

impl CaretPlace {
    /// Returns the caret of the active document with its text, as whoever runs the command may see it.
    ///
    /// # Errors
    ///
    /// Returns why not: no document is active, it shows no text, or it is closed to whoever asks.
    pub(crate) fn of_active_document(app: &App) -> Result<Self, String> {
        let document = active_document(app).ok_or_else(|| "No document is open to run tests from.".to_owned())?;
        let surface = document.text_surface(app)?.ok_or_else(|| NO_TEXT.to_owned())?;
        let (text, caret) = surface.text_snapshot(app).zip(surface.caret(app)).ok_or_else(|| NO_TEXT.to_owned())?;
        Ok(Self { file: document.path().to_path_buf(), text, caret, structure: surface.structure_provider(app) })
    }

    /// Returns the place of the caret: the innermost type around it and the method around it, as the navigation bar knows them (DOCWELL-042). This reads
    /// the whole text, so it is called off the UI thread.
    pub(crate) fn test_place(&self) -> TestPlace {
        let outline = self.structure.as_ref().and_then(|structure| structure.navigation_outline(&self.text));
        let around = outline.as_ref().and_then(|known| known.type_at(self.caret));
        TestPlace {
            file: self.file.clone(),
            type_name: around.map(|found| without_type_parameters(&found.full_name)),
            method_name: around.and_then(|found| found.member_at(self.caret)).map(|member| without_type_parameters(&member.name)),
        }
    }
}

/// Returns `name` without the type parameters in it: `Shop.Box<T>.Lid<K, V>` is `Shop.Box.Lid`. The tests are not named with them.
pub(crate) fn without_type_parameters(name: &str) -> String {
    let mut depth = 0_usize;
    let mut plain = String::with_capacity(name.len());
    for character in name.chars() {
        match character {
            '<' => depth = depth.saturating_add(1),
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(character),
            _ => {}
        }
    }
    plain
}

#[cfg(test)]
#[path = "../tests/unit/test_place.rs"]
mod tests;
