//! The commands of the Bookmarks window (BOOKMARK-040 to BOOKMARK-046). All of them work without a window. None of their arguments is declared as required: a
//! command that misses one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::{collections::HashSet, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, DocumentWell, SelectionChange, register_column_commands};

use crate::{
    bookmark::BookmarkId,
    bookmark_column::arranged_columns,
    bookmark_commands::go_to_bookmark,
    bookmark_rows::{BookmarkRow, BookmarkRowKey},
    bookmark_target::PLACE_PARAMETERS,
    bookmarks_view::{BookmarksView, NOTHING_SELECTED},
    row_argument::{FILE_PARAMETER, FOLDER, FOLDER_PARAMETER, LINE_PARAMETER, RowArgument, bookmark_at, folder_called},
};

/// View > Bookmark Window: shows the window.
const SHOW_BOOKMARKS: CommandId = CommandId::new("view.bookmark-window");
/// Selects a row.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("bookmarks.select-row");
/// Selects every row.
const SELECT_ALL: CommandId = CommandId::new("bookmarks.select-all");
/// Opens or closes a folder.
pub(crate) const TOGGLE_FOLDER: CommandId = CommandId::new("bookmarks.toggle-folder");
/// Toolbar: New Folder.
pub(crate) const NEW_FOLDER: CommandId = CommandId::new("bookmarks.new-folder");
/// Switches a bookmark, or all in a folder.
pub(crate) const SET_ENABLED: CommandId = CommandId::new("bookmarks.set-enabled");
/// Switches what is selected.
pub(crate) const SWITCH_SELECTED: CommandId = CommandId::new("bookmarks.switch-selected");
/// Goes to a bookmark.
pub(crate) const GO_TO: CommandId = CommandId::new("bookmarks.go-to");
/// Toolbar and menu of a row: Delete.
pub(crate) const DELETE: CommandId = CommandId::new("bookmarks.delete");
/// Menu of a row: Rename.
pub(crate) const RENAME: CommandId = CommandId::new("bookmarks.rename");
/// Closes the text box with a name.
pub(crate) const CANCEL_RENAME: CommandId = CommandId::new("bookmarks.cancel-rename");
/// Puts bookmarks or a folder elsewhere.
pub(crate) const MOVE: CommandId = CommandId::new("bookmarks.move");

/// The key context of the window, where the shortcuts for its rows work.
pub(crate) const BOOKMARKS_KEY_CONTEXT: &str = "Bookmarks";

/// The name of the argument with a new name.
pub(crate) const NAME: &str = "name";
/// The name of the argument with the folder that bookmarks are put into.
pub(crate) const INTO: &str = "into";
/// The name of the argument with the file of the bookmark that others are put behind.
pub(crate) const AFTER_FILE: &str = "after-file";
/// The name of the argument with its line.
pub(crate) const AFTER_LINE: &str = "after-line";
/// The name of the argument with the folder that another one is put before.
pub(crate) const BEFORE_FOLDER: &str = "before-folder";

/// The inputs of [`SELECT_ROW`].
const ROW_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    FOLDER_PARAMETER,
    text_parameter("selection", "What becomes of the rows selected before: only, toggle or range. It is only when this is left out."),
];

/// The input of [`TOGGLE_FOLDER`].
const FOLDER_PARAMETERS: &[CommandParameter] = &[FOLDER_PARAMETER];

/// The input of [`NEW_FOLDER`].
const NEW_FOLDER_PARAMETERS: &[CommandParameter] =
    &[text_parameter(NAME, "What the folder is called. When this is left out it gets a number, and the user can type its name in the window.")];

/// The inputs of [`SET_ENABLED`].
const SWITCH_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    FOLDER_PARAMETER,
    text_parameter("on", "true to enable the bookmark or all in the folder, false to disable them. It has to be given."),
];

/// The inputs of [`RENAME`].
const RENAME_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    FOLDER_PARAMETER,
    text_parameter(
        NAME,
        "The new name, one line with at most 100 characters. When the user leaves it out, a text box opens in the window; an agent has to give it.",
    ),
];

/// The inputs of [`MOVE`].
const MOVE_PARAMETERS: &[CommandParameter] = &[
    FILE_PARAMETER,
    LINE_PARAMETER,
    FOLDER_PARAMETER,
    text_parameter(
        INTO,
        "For a bookmark: the name of the folder that it is put into. An empty one, or none, puts it into no folder. Is the bookmark selected, all selected ones go with it.",
    ),
    CommandParameter {
        name: AFTER_FILE,
        description: "For a bookmark: the file of the bookmark in that folder that it is put behind. It is put first when this is left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    text_parameter(AFTER_LINE, "The line of that bookmark, counted from one. It goes with after-file."),
    text_parameter(BEFORE_FOLDER, "For a folder: the name of the folder that it is put before. It is put last when this is left out."),
];

/// Returns a parameter `name` with a text.
const fn text_parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Returns a command whose shortcut works in the window alone, where it goes before that of any command that works everywhere.
const fn in_window(id: CommandId, label: &'static str, shortcut: &'static str) -> Command {
    Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(BOOKMARKS_KEY_CONTEXT).with_preferred_context(BOOKMARKS_KEY_CONTEXT)
}

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_BOOKMARKS, "Bookmark Window").with_shortcut("Ctrl+W, B").with_icon("bookmark")
}

/// Registers the commands that act on `view`. They open files in `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_window_commands(app: &mut App, view: &Entity<BookmarksView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    register_row_commands(app, view)?;
    register_selected_commands(app, view)?;
    register_naming_commands(app, view)?;
    register_move(app, view)?;
    register_go_to(app, view, documents)?;
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Returns a handler that does `work` on `view` with the arguments.
fn acting(
    view: &Entity<BookmarksView>,
    work: impl Fn(&mut BookmarksView, &CommandArguments, &mut Context<'_, BookmarksView>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = view.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Enables the commands `ids` while a row of `view` is selected.
fn enable_when_selected(app: &mut App, view: &Entity<BookmarksView>, ids: &[CommandId]) {
    for id in ids {
        let read = view.clone();
        CommandDispatcher::set_enablement(app, *id, Rc::new(move |asked_app| read.read(asked_app).current(asked_app).is_some()));
    }
}

/// Registers the commands for rows that their arguments name.
fn register_row_commands(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), CommandError> {
    let select = acting(view, |this, arguments, context| {
        let RowArgument(key) = RowArgument::required(arguments, this, context)?;
        let name = arguments.get("selection").unwrap_or(SelectionChange::Only.name());
        let change = SelectionChange::from_name(name).ok_or_else(|| format!("selection must be only, toggle or range, not \"{name}\"."))?;
        this.select(key, change, context)
    });
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Bookmark Row").with_parameters(ROW_PARAMETERS), Some(select))?;
    let select_all = acting(view, |this, _, context| {
        this.select_all(context);
        Ok(())
    });
    CommandDispatcher::register(app, in_window(SELECT_ALL, "Select All Bookmarks", "Ctrl+A"), Some(select_all))?;
    let toggle = acting(view, |this, arguments, context| {
        let folder = folder_called(argument(arguments, FOLDER)?, this, context)?;
        this.toggle_folder(folder, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_FOLDER, "Collapse or Expand Bookmark Folder").with_parameters(FOLDER_PARAMETERS), Some(toggle))?;
    let set_enabled = acting(view, |this, arguments, context| {
        let ids = RowArgument::required(arguments, this, context)?.bookmarks(this, context);
        let is_on = match argument(arguments, "on")? {
            "true" => true,
            "false" => false,
            other => return Err(format!("on must be true or false, not \"{other}\".")),
        };
        this.service().clone().update(context, |service, service_context| service.set_enabled(&ids, is_on, service_context));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_ENABLED, "Enable or Disable Bookmarks").with_parameters(SWITCH_PARAMETERS), Some(set_enabled))
}

/// Registers the commands for the selected rows, which are disabled while none is selected.
fn register_selected_commands(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), CommandError> {
    let delete = acting(view, |this, _, context| this.delete_selected(context));
    CommandDispatcher::register(app, in_window(DELETE, "Delete", "Del").with_icon("remove"), Some(delete))?;
    let switch = acting(view, |this, _, context| {
        let ids = this.bookmarks_of(&this.selected(context), context);
        if ids.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        this.service().clone().update(context, |service, service_context| {
            let are_all_on = ids.iter().all(|id| service.list().get(*id).is_none_or(|bookmark| bookmark.is_enabled));
            service.set_enabled(&ids, !are_all_on, service_context);
        });
        Ok(())
    });
    CommandDispatcher::register(app, in_window(SWITCH_SELECTED, "Enable or Disable Selected Bookmarks", "Space"), Some(switch))?;
    let named = view.clone();
    let label = move |asked_app: &App| {
        let this = named.read(asked_app);
        let list = this.service().read(asked_app).list();
        let ids = this.bookmarks_of(&this.selected(asked_app), asked_app);
        let are_all_on = !ids.is_empty() && ids.iter().all(|id| list.get(*id).is_none_or(|bookmark| bookmark.is_enabled));
        if are_all_on { "Disable".into() } else { "Enable".into() }
    };
    CommandDispatcher::set_label(app, SWITCH_SELECTED, Rc::new(label));
    enable_when_selected(app, view, &[DELETE, SWITCH_SELECTED]);
    Ok(())
}

/// Registers the commands that make folders and change names (BOOKMARK-044).
fn register_naming_commands(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), CommandError> {
    let new_folder = acting(view, |this, arguments, context| {
        let name = arguments.get(NAME).map(str::to_owned);
        let service = this.service().clone();
        let id = service.update(context, |service, service_context| service.change_folders(|list| list.add_folder(name.as_deref()), service_context))?;
        if name.is_none() && is_user(context) { this.begin_renaming(BookmarkRowKey::Folder(id), context) } else { Ok(()) }
    });
    let new_folder_command = Command::new(NEW_FOLDER, "New Folder").with_icon("new-folder").with_parameters(NEW_FOLDER_PARAMETERS);
    CommandDispatcher::register(app, new_folder_command, Some(new_folder))?;
    let rename = acting(view, |this, arguments, context| {
        let key = match RowArgument::of(arguments, this, context)? {
            Some(RowArgument(key)) => key,
            None => this.current(context).ok_or(NOTHING_SELECTED)?.key(),
        };
        match arguments.get(NAME) {
            Some(name) => this.rename(key, name, context),
            None if is_user(context) => this.begin_renaming(key, context),
            None => Err("The argument name is missing.".to_owned()),
        }
    });
    CommandDispatcher::register(app, in_window(RENAME, "Rename", "F2").with_icon("rename").with_parameters(RENAME_PARAMETERS), Some(rename))?;
    enable_when_selected(app, view, &[RENAME]);
    let cancel = acting(view, |this, _, context| if is_user(context) { this.cancel_renaming(context) } else { Err("The user is typing a name.".to_owned()) });
    CommandDispatcher::register(app, Command::new(CANCEL_RENAME, "Cancel Renaming in Bookmarks"), Some(cancel))
}

/// Registers the command that does what dragging a row does (BOOKMARK-045).
fn register_move(app: &mut App, view: &Entity<BookmarksView>) -> Result<(), CommandError> {
    let place = acting(view, |this, arguments, context| {
        let RowArgument(key) = RowArgument::required(arguments, this, context)?;
        let service = this.service().clone();
        let id = match key {
            BookmarkRowKey::Folder(folder) => {
                let before = arguments.get(BEFORE_FOLDER).map(|name| folder_called(name, this, context)).transpose()?;
                return service.update(context, |changed, service_context| {
                    changed.change_folders(
                        |list| {
                            list.place_folder(folder, before);
                            Ok(())
                        },
                        service_context,
                    )
                });
            }
            BookmarkRowKey::Bookmark(id) => id,
        };
        let into = arguments.get(INTO).filter(|name| !name.is_empty()).map(|name| folder_called(name, this, context)).transpose()?;
        let after = match (arguments.get(AFTER_FILE), arguments.get(AFTER_LINE)) {
            (None, None) => None,
            (Some(file), Some(line)) => Some(bookmark_at(file, line, this, context)?),
            (Some(_), None) | (None, Some(_)) => return Err("after-file and after-line go together: give both.".to_owned()),
        };
        if after.and_then(|other| service.read(context).list().get(other)).is_some_and(|other| other.folder != into) {
            return Err("The bookmark that it is to be put behind is not in that folder.".to_owned());
        }
        let ids = moved_with(id, this, context);
        service.update(context, |changed, service_context| {
            changed.change_folders(
                |list| {
                    list.place(&ids, into, after);
                    Ok(())
                },
                service_context,
            )
        })
    });
    CommandDispatcher::register(app, Command::new(MOVE, "Move Bookmarks").with_parameters(MOVE_PARAMETERS), Some(place))
}

/// Returns the bookmarks of `view` that are moved with the bookmark `id`: all that are selected if it is one of them.
fn moved_with(id: BookmarkId, view: &BookmarksView, app: &App) -> HashSet<BookmarkId> {
    let mut ids = HashSet::from([id]);
    if view.selection().contains(BookmarkRowKey::Bookmark(id)) {
        ids.extend(view.selected(app).iter().filter_map(|row| match row {
            BookmarkRow::Bookmark { id: other, .. } => Some(*other),
            BookmarkRow::Folder { .. } => None,
        }));
    }
    ids
}

/// Registers the command that goes to a bookmark (BOOKMARK-023).
fn register_go_to(app: &mut App, view: &Entity<BookmarksView>, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let (asked, opened_in) = (view.clone(), documents.clone());
    let go: CommandHandler = Rc::new(move |arguments, handler_app| {
        let this = asked.read(handler_app);
        let key = RowArgument::of(arguments, this, handler_app)?.map(|RowArgument(key)| key);
        match key.or_else(|| this.current(handler_app).map(|row| row.key())).ok_or(NOTHING_SELECTED)? {
            BookmarkRowKey::Bookmark(id) => {
                let service = this.service().clone();
                go_to_bookmark(&service, &opened_in, id, handler_app)
            }
            BookmarkRowKey::Folder(_) => Err("A folder is no place to go to.".to_owned()),
        }
    });
    CommandDispatcher::register(app, Command::new(GO_TO, "Go To").with_parameters(PLACE_PARAMETERS), Some(go))?;
    let read = view.clone();
    let is_enabled = move |asked_app: &App| matches!(read.read(asked_app).current(asked_app), Some(BookmarkRow::Bookmark { .. }));
    CommandDispatcher::set_enablement(app, GO_TO, Rc::new(is_enabled));
    Ok(())
}

/// Returns whether the user is behind what happens now, and no agent.
fn is_user(app: &App) -> bool {
    CommandDispatcher::origin(app) == CommandOrigin::User
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}
