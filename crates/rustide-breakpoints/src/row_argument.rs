//! The [`RowArgument`] type: how commands and states name a row of the Breakpoints window (BREAKPOINT-074).

use std::path::Path;

use gpui::App;
use rustide_commands::{CommandArguments, CommandParameter, ParameterKind};
use rustide_platform::plain_path;
use rustide_user_interface::{BreakpointId, FileAccess, ListedBreakpoint};

use crate::{
    breakpoint_rows::{BreakpointRow, BreakpointRowKey},
    breakpoint_target::{FILE, LINE},
    breakpoints_view::BreakpointsView,
    window_commands::GROUP,
};

/// The name of the argument with the place in the line.
const CHARACTER: &str = "character";

/// What a command says about a breakpoint that is not there, or that the agent who runs it is not given.
const NO_SUCH_BREAKPOINT: &str = "There is no such breakpoint.";

/// The parameters that name a breakpoint.
pub(crate) const FILE_PARAMETER: CommandParameter = CommandParameter {
    name: FILE,
    description: "The path of the source file of a breakpoint, as the state gives it. It goes with the line.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// See [`FILE_PARAMETER`].
pub(crate) const LINE_PARAMETER: CommandParameter =
    CommandParameter { name: LINE, description: "The line on which the breakpoint begins, counted from one.", kind: ParameterKind::Text, is_required: false };

/// See [`FILE_PARAMETER`].
pub(crate) const CHARACTER_PARAMETER: CommandParameter = CommandParameter {
    name: CHARACTER,
    description: "The character at which the breakpoint begins, counted from one. It can be left out when only one breakpoint begins on the line.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The parameter that names a group.
pub(crate) const GROUP_PARAMETER: CommandParameter =
    CommandParameter { name: GROUP, description: "The name of a breakpoint group, whatever its capitals.", kind: ParameterKind::Text, is_required: false };

/// A row that the arguments of a command name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowArgument {
    /// A breakpoint.
    Breakpoint(BreakpointId),
    /// A group, as it is written.
    Group(String),
}

impl RowArgument {
    /// Returns what `arguments` name in `view`, or `None` when they name nothing.
    ///
    /// # Errors
    ///
    /// Returns that they name two things or only a part of one, or that there is no such thing.
    pub(crate) fn of(arguments: &CommandArguments, view: &BreakpointsView, app: &App) -> Result<Option<Self>, String> {
        let place = (arguments.get(FILE), arguments.get(LINE), arguments.get(CHARACTER));
        match (place, arguments.get(GROUP)) {
            ((None, None, None), None) => Ok(None),
            ((None, None, None), Some(name)) => view.group_named(name, app).map(|group| Some(Self::Group(group))),
            ((Some(file), Some(line), character), None) => breakpoint_at(file, line, character, view, app).map(|id| Some(Self::Breakpoint(id))),
            (_, Some(_)) => Err("Give either a breakpoint or a group, not both.".to_owned()),
            (_, None) => Err("The file and the line go together: give both.".to_owned()),
        }
    }

    /// Returns what `arguments` name in `view`.
    ///
    /// # Errors
    ///
    /// Returns what [`RowArgument::of`] does, or that they name nothing.
    pub(crate) fn required(arguments: &CommandArguments, view: &BreakpointsView, app: &App) -> Result<Self, String> {
        Self::of(arguments, view, app)?.ok_or_else(|| "Give a breakpoint with its file and line, or a group.".to_owned())
    }

    /// Returns the arguments that name `row`.
    pub(crate) fn arguments_for(row: &BreakpointRow) -> CommandArguments {
        match row {
            BreakpointRow::Breakpoint { listed, .. } => Self::arguments_for_breakpoint(listed),
            BreakpointRow::Group { name, .. } => CommandArguments::default().with(GROUP, name.clone()),
        }
    }

    /// Returns the arguments that name `listed`.
    fn arguments_for_breakpoint(listed: &ListedBreakpoint) -> CommandArguments {
        let breakpoint = &listed.breakpoint;
        let place = CommandArguments::default().with(FILE, breakpoint.path.to_string_lossy()).with(LINE, breakpoint.line().to_string());
        place.with(CHARACTER, breakpoint.column().to_string())
    }

    /// Returns the key of the row in `view`.
    ///
    /// # Errors
    ///
    /// Returns that the group is gone.
    pub(crate) fn key(&self, view: &BreakpointsView) -> Result<BreakpointRowKey, String> {
        match self {
            Self::Breakpoint(id) => Ok(BreakpointRowKey::Breakpoint(*id)),
            Self::Group(name) => view.key_of_group(name),
        }
    }

    /// Returns the breakpoints that are meant: the one, or those in the group.
    pub(crate) fn breakpoints(&self, view: &BreakpointsView, app: &App) -> Vec<BreakpointId> {
        match self {
            Self::Breakpoint(id) => vec![*id],
            Self::Group(name) => view.members_of(name, app),
        }
    }
}

/// Returns the breakpoint of `view` that begins on `line` of `file`, at `character` if that is given.
///
/// # Errors
///
/// Returns that a number is none, that there is no such breakpoint, or that there are several.
fn breakpoint_at(file: &str, line: &str, character: Option<&str>, view: &BreakpointsView, app: &App) -> Result<BreakpointId, String> {
    let number = |text: &str| text.parse::<u32>().map_err(|_| "The line and the character have to be numbers from 1 on.".to_owned());
    let (line, character) = (number(line)?, character.map(number).transpose()?);
    let (service, access) = (view.service().read(app), FileAccess::now(app));
    let path = plain_path(Path::new(file)).unwrap_or_else(|| Path::new(file).to_path_buf());
    let begins_there = |listed: &&ListedBreakpoint| {
        listed.breakpoint.line() == line && character.is_none_or(|wanted| listed.breakpoint.column() == wanted) && service.may_use(listed, &access)
    };
    let mut found = service.in_file(&path).filter(begins_there);
    let first = found.next().ok_or(NO_SUCH_BREAKPOINT)?;
    if found.next().is_some() { Err("Several breakpoints begin on that line: give the character too.".to_owned()) } else { Ok(first.id) }
}
