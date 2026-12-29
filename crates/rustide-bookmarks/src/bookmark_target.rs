//! The [`BookmarkTarget`] type.

use std::path::PathBuf;

use gpui::{App, Entity};
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_platform::plain_path;
use rustide_text::{LineIndex, TextSnapshot};
use rustide_user_interface::{DocumentEntry, DocumentWell, FileAccess};
use rustide_workspace::SourcePosition;

/// The name of the argument with the file.
pub(crate) const FILE: &str = "file";

/// The name of the argument with the line.
pub(crate) const LINE: &str = "line";

/// The argument with the file.
const FILE_PARAMETER: CommandParameter = CommandParameter {
    name: FILE,
    description: "The path of the file. Without it and the line, the command acts at the caret of the active document.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The argument with the line.
const LINE_PARAMETER: CommandParameter =
    CommandParameter { name: LINE, description: "The line, counted from one. It goes with the file.", kind: ParameterKind::Text, is_required: false };

/// The parameters of a command for the bookmark of a line.
pub(crate) const PLACE_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER];

/// The line that a command for bookmarks acts on.
#[derive(Debug, Clone)]
pub(crate) struct BookmarkTarget {
    /// The file.
    pub(crate) path: PathBuf,
    /// The line, counted from one.
    pub(crate) line: u32,
    /// What whoever runs the command may use.
    pub(crate) access: FileAccess,
}

impl BookmarkTarget {
    /// Returns what a command with `arguments` acts on, if whoever is behind it may use the file (BOOKMARK-061).
    ///
    /// # Errors
    ///
    /// Returns why there is nothing to act on. The refusal of a file does not say whether it exists, and no message names the file, since every reader of the
    /// status bar gets it.
    pub(crate) fn of(arguments: &CommandArguments, documents: &Entity<DocumentWell>, app: &App) -> Result<Self, String> {
        let access = FileAccess::now(app);
        let (path, line) = match (arguments.get(FILE), arguments.get(LINE)) {
            (Some(file), Some(line)) => (PathBuf::from(file), line_number(line)?),
            (None, None) => {
                let target = Self::at_caret(documents, app)?.ok_or("No document with a caret is active.")?;
                target.access.check(&target.path, None)?;
                return Ok(target);
            }
            (Some(_), None) | (None, Some(_)) => return Err("The file and the line go together: give both or neither.".to_owned()),
        };
        access.check(&path, None)?;
        if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
            return Err("The file has to be given with its absolute path.".to_owned());
        }
        Ok(Self { path: plain_path(&path).unwrap_or(path), line, access })
    }

    /// Returns the line of the caret in the active document, or `None` when none shows the text of a file.
    ///
    /// # Errors
    ///
    /// Returns why not, when the document is closed to whoever runs the command.
    pub(crate) fn at_caret(documents: &Entity<DocumentWell>, app: &App) -> Result<Option<Self>, String> {
        let Some(entry) = documents.read(app).active_view(app).filter(|entry| entry.path().is_absolute()) else { return Ok(None) };
        let Some(surface) = entry.text_surface(app)? else { return Ok(None) };
        let place = surface.caret(app).zip(surface.text_snapshot(app)).map(|(offset, text)| SourcePosition::of(offset, &text));
        Ok(place.map(|caret| Self { path: entry.path().to_path_buf(), line: caret.line, access: FileAccess::now(app) }))
    }

    /// Returns where a bookmark on the line stands (BOOKMARK-011). In a file that is not open only the line is known.
    ///
    /// # Errors
    ///
    /// Returns that the file has no such line, or why its text is closed to whoever runs the command.
    pub(crate) fn place(&self, documents: &Entity<DocumentWell>, app: &App) -> Result<SourcePosition, String> {
        let text = open_text(documents.read(app).find(&self.path), app)?;
        let column = match text {
            Some(text) => first_column(&text, self.line).map_err(|()| format!("The file has no line {}.", self.line))?,
            None => None,
        };
        Ok(SourcePosition { line: self.line, column })
    }
}

/// Returns the number of a line that `text` stands for.
///
/// # Errors
///
/// Returns that it is none.
pub(crate) fn line_number(text: &str) -> Result<u32, String> {
    text.parse::<u32>().ok().filter(|number| *number > 0).ok_or_else(|| "The line has to be a number from 1 on.".to_owned())
}

/// Returns the text of the document `entry`, if there is one that shows a text.
fn open_text(entry: Option<&DocumentEntry>, app: &App) -> Result<Option<TextSnapshot>, String> {
    let Some(surface) = entry.map(|entry| entry.text_surface(app)).transpose()?.flatten() else { return Ok(None) };
    Ok(surface.text_snapshot(app))
}

/// Returns the column of the first character of `line` in `text` that is not white space, or `None` for a line without one. It is an error when there is no
/// such line.
fn first_column(text: &TextSnapshot, line: u32) -> Result<Option<u32>, ()> {
    let index = usize::try_from(line).unwrap_or(usize::MAX).saturating_sub(1);
    let start = text.line_start(LineIndex::new(index)).ok_or(())?;
    let mut column = 1_u32;
    for character in text.chars_after(start) {
        if matches!(character, '\n' | '\r') {
            return Ok(None);
        }
        if !character.is_whitespace() {
            return Ok(Some(column));
        }
        column = column.saturating_add(u32::try_from(character.len_utf16()).unwrap_or(1));
    }
    Ok(None)
}
