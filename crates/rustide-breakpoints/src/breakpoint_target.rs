//! The [`BreakpointTarget`] type.

use std::path::{Path, PathBuf};

use gpui::{App, Entity};
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_editor_view::TextInUse;
use rustide_platform::plain_path;
use rustide_user_interface::{BreakpointId, BreakpointService, DocumentWell, FileAccess, ListedBreakpoint};
use rustide_workspace::SourcePosition;

/// The name of the argument with the file.
pub(crate) const FILE: &str = "file";

/// The name of the argument with the line.
pub(crate) const LINE: &str = "line";

/// The name of the argument with the place in the line.
pub(crate) const CHARACTER: &str = "character";

/// The argument with the file.
pub(crate) const FILE_PARAMETER: CommandParameter = CommandParameter {
    name: FILE,
    description: "The path of the source file. Without it and the line, the command acts at the caret of the active document.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The argument with the line.
pub(crate) const LINE_PARAMETER: CommandParameter =
    CommandParameter { name: LINE, description: "The line, counted from one. It goes with the file.", kind: ParameterKind::Text, is_required: false };

/// The parameters of a command for the breakpoints of a line (BREAKPOINT-053).
pub(crate) const PLACE_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER];

/// The line that a command for breakpoints acts on.
#[derive(Debug, Clone)]
pub(crate) struct BreakpointTarget {
    /// The file.
    pub(crate) path: PathBuf,
    /// The line, counted from one.
    pub(crate) line: u32,
    /// The character at which the breakpoint that is meant begins, counted from one, or `None` when every one on the line is (BREAKPOINT-105).
    pub(crate) character: Option<u32>,
    /// Where the caret is, when the command acts at the caret.
    pub(crate) caret: Option<SourcePosition>,
    /// What whoever runs the command may use.
    pub(crate) access: FileAccess,
}

impl BreakpointTarget {
    /// Returns what a command with `arguments` acts on, if whoever is behind it may use the file (BREAKPOINT-053, BREAKPOINT-055).
    ///
    /// # Errors
    ///
    /// Returns why there is nothing to act on. The refusal of a file does not say whether it exists, and no message names the file, since every reader of the
    /// status bar gets it.
    pub(crate) fn of(arguments: &CommandArguments, documents: &Entity<DocumentWell>, app: &App) -> Result<Self, String> {
        let (path, line_text) = match (arguments.get(FILE), arguments.get(LINE)) {
            (Some(file), Some(line)) => (PathBuf::from(file), line),
            (None, None) if arguments.get(CHARACTER).is_some() => return Err("The character goes with the file and the line: give all three.".to_owned()),
            (None, None) => {
                let target = Self::at_caret(documents, app)?.ok_or("No document with a caret is active.")?;
                target.access.check(&target.path, None)?;
                return Ok(target);
            }
            (Some(_), None) | (None, Some(_)) => return Err("The file and the line go together: give both or neither.".to_owned()),
        };
        let access = FileAccess::now(app);
        access.check(&path, None)?;
        if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
            return Err("The file has to be given with its absolute path.".to_owned());
        }
        let number = |text: &str| text.parse::<u32>().ok().filter(|number| *number > 0);
        let line = number(line_text).ok_or("The line has to be a number from 1 on.")?;
        let character = arguments.get(CHARACTER).map(|text| number(text).ok_or("The character has to be a number from 1 on.")).transpose()?;
        // A path that only the disk can write plainly stays as it is here, and is looked up in the background when a breakpoint is set.
        Ok(Self { path: plain_path(&path).unwrap_or(path), line, character, caret: None, access })
    }

    /// Returns the line of the caret in the active document, or in the view of a file inside it, or `None` when none shows a text. In a comparison it is that
    /// of the side with the open document, also between the lines of a document, and `None` on another side (COMPARE-036).
    ///
    /// # Errors
    ///
    /// Returns why not, when the document is closed to whoever runs the command.
    pub(crate) fn at_caret(documents: &Entity<DocumentWell>, app: &App) -> Result<Option<Self>, String> {
        if let Some(text) = TextInUse::find(app).filter(|text| text.comparison().is_some()) {
            let place = text.caret(app).zip(text.snapshot(app)).filter(|_| text.is_document(app));
            let caret = place.map(|(offset, snapshot)| SourcePosition::of(offset, &snapshot));
            return Ok(caret.map(|caret| Self { path: text.file(app), line: caret.line, character: None, caret: Some(caret), access: FileAccess::now(app) }));
        }
        let Some(entry) = documents.read(app).active_view(app) else { return Ok(None) };
        let Some(surface) = entry.text_surface(app)? else { return Ok(None) };
        let place = surface.caret(app).zip(surface.text_snapshot(app)).map(|(offset, text)| SourcePosition::of(offset, &text));
        Ok(place.map(|caret| Self { path: entry.path().to_path_buf(), line: caret.line, character: None, caret: Some(caret), access: FileAccess::now(app) }))
    }

    /// Returns the breakpoints of `service` that begin on the line, or at the character when one is given, as far as whoever runs the command may use them.
    pub(crate) fn breakpoints<'service>(&self, service: &'service BreakpointService) -> Vec<&'service ListedBreakpoint> {
        let there = breakpoints_on(service, &self.path, self.line).into_iter();
        let is_meant = |listed: &&ListedBreakpoint| self.character.is_none_or(|character| listed.breakpoint.column() == character);
        there.filter(is_meant).filter(|listed| service.may_use(listed, &self.access)).collect()
    }

    /// Returns the ids of those breakpoints.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn required_breakpoints(&self, service: &BreakpointService) -> Result<Vec<BreakpointId>, String> {
        let there: Vec<BreakpointId> = self.breakpoints(service).iter().map(|listed| listed.id).collect();
        if there.is_empty() { Err(self.none_there()) } else { Ok(there) }
    }

    /// Returns the message that no breakpoint begins there.
    pub(crate) fn none_there(&self) -> String {
        let line = self.line;
        self.character.map_or_else(
            || format!("No breakpoint begins on line {line}."),
            |character| format!("No breakpoint begins on line {line} at character {character}."),
        )
    }

    /// Returns the breakpoint that begins on the line and whose statement holds the caret.
    pub(crate) fn breakpoint_at_caret(&self, service: &BreakpointService) -> Option<BreakpointId> {
        let caret = self.caret?;
        let there = self.breakpoints(service);
        there.into_iter().find(|listed| listed.breakpoint.statement.contains(&caret)).map(|listed| listed.id)
    }
}

/// Returns the breakpoints of `service` that begin on `line` of the file at `path`, by place.
pub(crate) fn breakpoints_on<'service>(service: &'service BreakpointService, path: &Path, line: u32) -> Vec<&'service ListedBreakpoint> {
    service.in_file(path).filter(|listed| listed.breakpoint.line() == line).collect()
}

/// Returns the name of the file at `path`, or the path when it has none, for messages.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
