//! The [`TextInTab`] type: an editor that a feature shows inside a tab of its own, with a text that no document has (MERGEEDITOR-012, MERGEEDITOR-055).

use std::{cell::Cell, path::PathBuf, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_editor::{EditorModel, RowRooms, Selection, ZoomLevel};
use rustide_platform::PathDestination;
use rustide_text::{ComparedSide, LineIndex, TextPosition};
use rustide_workspace::TextFile;

use crate::{EditorView, TextInTabLook, compared_editor::ComparedRole, editor_navigation::NavigationReport, editor_view::PlaceToShow};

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
/// To lay several such texts out beside each other, a feature puts room above their lines with [`EditorView::set_row_rooms`], marks blocks of lines with
/// [`EditorView::set_look_in_tab`], and brings each to where another one is with [`EditorView::view_place`] and [`EditorView::take_view_place`]. Nothing here
/// knows of the other texts.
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

/// How far a [`TextInTab`] is scrolled, and its zoom, for another one that shows the same place (MERGEEDITOR-054).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewPlace {
    /// How far it is scrolled down, in heights of a row.
    top: f32,
    /// How far it is scrolled right, in columns.
    left: f32,
    /// Its zoom.
    zoom: ZoomLevel,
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

    /// Puts the caret at the start of `line` without scrolling there.
    pub fn put_caret_on_line(&mut self, line: LineIndex, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else { return };
        let offset = model.snapshot().offset_of(TextPosition { line, ..TextPosition::default() });
        model.set_selection(Selection::caret(offset));
        context.notify();
    }

    /// Takes over what the feature adds to the text.
    pub fn set_look_in_tab(&mut self, look: TextInTabLook, context: &mut Context<'_, Self>) {
        self.look_in_tab = Some(look);
        context.notify();
    }

    /// Puts `rooms` above the lines, in place of those that were there. The line of the caret stays where it is on the screen when it is in view, and otherwise
    /// the line at the top.
    pub fn set_row_rooms(&mut self, rooms: RowRooms, context: &mut Context<'_, Self>) {
        let anchor = self.line_to_keep();
        let Ok(model) = self.model_mut() else { return };
        if *model.row_rooms() == rooms {
            return;
        }
        model.set_row_rooms(rooms);
        if let Some((line, below_top)) = anchor.filter(|_| self.scroll_top > 0.0) {
            self.keep_line_at(line, below_top);
        } else {
            self.follow_rows();
        }
        context.notify();
    }

    /// Returns how far the text is scrolled, and its zoom, or `None` while it has no text.
    pub fn view_place(&self) -> Option<ViewPlace> {
        let zoom = self.model().map(EditorModel::zoom)?;
        Some(ViewPlace { top: self.scroll_top, left: self.scroll_left, zoom })
    }

    /// Scrolls and zooms to `place`, that of another text, as far as this one goes.
    pub fn take_view_place(&mut self, place: ViewPlace, context: &mut Context<'_, Self>) {
        self.take_zoom(place.zoom, context);
        self.scroll_to(place.top, place.left);
        context.notify();
    }

    /// Returns how many heights of a row the line of the caret is below the start of the text, or `None` while there is no text.
    pub fn caret_depth(&self) -> Option<f32> {
        let model = self.model()?;
        Some(self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line())))
    }

    /// Puts the caret on the line that is `depth` heights of a row below the start of the text, without scrolling. Where there is only room, it is the line
    /// above.
    pub fn put_caret_at_depth(&mut self, depth: f32, context: &mut Context<'_, Self>) {
        let Some(line) = self.model().map(|model| {
            let display = model.outlining().display_map();
            display.line_of_row(display.place_at(depth, self.hint_height).row)
        }) else {
            return;
        };
        if self.model().is_some_and(|model| model.caret_line() != line) {
            self.put_caret_on_line(line, context);
        }
    }
}
