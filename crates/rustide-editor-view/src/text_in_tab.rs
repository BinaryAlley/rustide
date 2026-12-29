//! The [`TextInTab`] type: an editor that a feature shows inside a tab of its own, with a text that no document has (MERGEEDITOR-012, MERGEEDITOR-055).

use std::{cell::Cell, path::PathBuf, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_platform::PathDestination;
use rustide_text::{ComparedSide, LineIndex, TextPosition};
use rustide_workspace::TextFile;

use crate::{EditorView, compared_editor::ComparedRole, editor_navigation::NavigationReport, editor_view::PlaceToShow};

/// A text that belongs to a file and is not the text of its document, in an editor that is a part of a feature's tab, such as one of the texts of a merge.
///
/// # The contract
///
/// A feature provides the text, which it has read or put together in the background, the path of the file that it is of, whose extension tells the language,
/// where that path leads, and whether the user can change it. [`Self::create`] makes the editor and opens no tab: the feature draws the editor inside its own
/// document view and returns the one that has the keyboard from [`rustide_user_interface::DocumentView::held_view`].
///
/// It gets in return: the editor with colors, search, selection and copying, and every command that moves or edits in the active document while its tab is the
/// active one, but no change marks, reference counts, breakpoints, outlining, completion list or language service, because the lines are not those of the file.
/// Nothing saves the text. Undo and Redo reach the feature's own view, which takes the steps of the editors that it holds as it sees fit.
///
/// It may rely on this: every such text has versions that no other one has while Rustide runs. A text with other words is another editor.
///
/// For an agent the text counts as closed until `destination` says that the path leads to a file that is open to it. Its commands look at the disk anew first
/// and do nothing when the path leads to a closed file by then (COMPARE-105).
#[derive(Debug)]
pub struct TextInTab {
    /// The full path of the file.
    pub path: PathBuf,
    /// The text.
    pub text: TextFile,
    /// Where the path was found to lead, or `None` while nobody has looked.
    pub destination: Option<PathDestination>,
    /// Whether the user can change the text.
    pub editing: TextInTabEditing,
}

/// Whether the user can change the text of a [`TextInTab`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInTabEditing {
    /// The user and every command can change it.
    Allowed,
    /// Nobody can change it.
    ReadOnly,
}

impl TextInTab {
    /// Creates the editor.
    pub fn create(self, app: &mut App) -> Entity<EditorView> {
        let role = ComparedRole::part_of_tab(self.editing, Rc::new(Cell::new(ComparedSide::Left)));
        let editor = EditorView::open_compared_text(self.path, self.text.into(), role, app);
        editor.update(app, |view, _| view.destination = self.destination);
        editor
    }
}

impl EditorView {
    /// Lets the next typing be a step of its own in the history, also when it goes on where the last one ended. A feature whose steps go beside those of a
    /// [`TextInTab`] calls this with each of them, so that Undo takes them in the order in which they were made (MERGEEDITOR-041).
    pub fn end_typing_run(&mut self) {
        if let Ok(model) = self.model_mut() {
            model.end_typing_run();
        }
    }

    /// Puts the caret at the start of `line` and shows that line in the middle when it is not in view. The navigation history does not hear of it, because the
    /// lines of a [`TextInTab`] are not those of the file.
    pub fn show_line(&mut self, line: LineIndex, context: &mut Context<'_, Self>) {
        let place = TextPosition { line, ..TextPosition::default() };
        self.go_to_place(place..place, PlaceToShow::CaretInMiddle, NavigationReport::Nothing, context);
    }
}
