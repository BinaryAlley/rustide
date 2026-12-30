//! The commands of the context menu of a document tab that no other place had before: closing several tabs, restoring a closed one, the path and the folder
//! of a file, and how the tabs are laid out (DOCWELL-057 to DOCWELL-062).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, ClipboardItem, Entity};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, PermissionNeed};

use crate::{
    CommandDispatcher, CommandHandler, DocumentEntry, DocumentError, DocumentFocus, DocumentWell, FileAccess, FolderProgram, FolderPrograms, OpenedAs,
    RUN_PROGRAMS, SettingsRegistry, StatusMessage, TabLayout, copy_to_clipboard,
    document_commands::{OPTIONAL_DOCUMENT_PARAMETERS, activating, document_path, open_or_activate, with_plain_path},
    document_well::OpenTab,
    document_well_settings::MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS,
    open_if_allowed,
    saving_before_closing::close_several_or_ask,
};

/// Closes every tab of the document well.
pub(crate) const CLOSE_ALL_TABS: CommandId = CommandId::new("window.close-all-tabs");

/// Closes the tabs of the documents only, not those of windows among them.
pub(crate) const CLOSE_DOCUMENT_TABS: CommandId = CommandId::new("window.close-document-tabs");

/// Closes every tab but one, the active document's by default.
pub(crate) const CLOSE_OTHER_TABS: CommandId = CommandId::new("window.close-other-tabs");

/// Closes every tab that is not pinned.
pub(crate) const CLOSE_ALL_BUT_PINNED: CommandId = CommandId::new("window.close-all-but-pinned");

/// Opens the file again whose tab was closed last.
pub(crate) const RESTORE_CLOSED_TAB: CommandId = CommandId::new("window.restore-closed-tab");

/// Puts the path of a document's file on the clipboard.
pub(crate) const COPY_FULL_PATH: CommandId = CommandId::new("window.copy-full-path");

/// Shows the folder of a document's file in the file manager of the system.
pub(crate) const OPEN_CONTAINING_FOLDER: CommandId = CommandId::new("window.open-containing-folder");

/// Lays the tabs out in several rows, or in one again.
pub(crate) const SHOW_TABS_IN_MULTIPLE_ROWS: CommandId = CommandId::new("window.show-tabs-in-multiple-rows");

/// Lets the mouse wheel over the tabs switch between one row and several, or not.
pub(crate) const TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL: CommandId = CommandId::new("window.toggle-multiple-rows-with-mouse-wheel");

/// Shows documents above each other.
pub(crate) const NEW_HORIZONTAL_DOCUMENT_GROUP: CommandId = CommandId::new("window.new-horizontal-document-group");

/// Shows documents beside each other.
pub(crate) const NEW_VERTICAL_DOCUMENT_GROUP: CommandId = CommandId::new("window.new-vertical-document-group");

/// What an agent is told when the file that would open again is closed to it.
const CLOSED_TO_AGENT: &str = "The file whose tab was closed last cannot be opened by an agent.";

/// What an agent is told when another tab was closed or restored while it was found out whether the agent may use the file.
const OTHER_TAB_CLOSED: &str = "Nothing was restored, because another tab was closed or restored meanwhile.";

/// What an agent that may not use the file reads in the status bar when a person copied its path.
const PATH_COPIED: &str = "Copied the path of a file";

/// What such an agent reads when the folder could not be shown.
const FOLDER_NOT_OPENED: &str = "The folder cannot be opened.";

/// What Restore Closed Tab tells an agent about where it reads how that went (DOCWELL-060).
const RESTORE_RESULT_NOTE: &str = "\"Started\" means that where the file really is, is still being looked up. How it ended is read as state: shell.documents has the file once it is open again, and otherwise shell.status-bar says why it was not opened.";

/// Registers the commands, whose handlers act on `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_document_tab_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    register_closing(app, documents, Command::new(CLOSE_ALL_TABS, "Close All Tabs"), |_, _| true)?;
    register_closing(app, documents, Command::new(CLOSE_DOCUMENT_TABS, "Close Document Tabs"), |tab, app| tab.entry.closes_with_solution(app))?;
    register_closing(app, documents, Command::new(CLOSE_ALL_BUT_PINNED, "Close All But Pinned"), |tab, _| !tab.is_pinned)?;
    register_close_others(app, documents)?;
    register_restore(app, documents)?;
    register_path_commands(app, documents)?;
    register_layout_commands(app, documents)?;
    CommandDispatcher::register_placeholder(app, Command::new(NEW_HORIZONTAL_DOCUMENT_GROUP, "New Horizontal Document Group"))?;
    CommandDispatcher::register_placeholder(app, Command::new(NEW_VERTICAL_DOCUMENT_GROUP, "New Vertical Document Group"))
}

/// Registers `command`, which closes the tabs that `is_closed` says, and is enabled while there is one (DOCWELL-059).
fn register_closing(
    app: &mut App,
    documents: &Entity<DocumentWell>,
    command: Command,
    is_closed: impl Fn(&OpenTab<'_>, &App) -> bool + Copy + 'static,
) -> Result<(), CommandError> {
    let id = command.id;
    let close_documents = documents.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| {
        let closed: Vec<DocumentEntry> =
            close_documents.read(handler_app).tabs().filter(|tab| is_closed(tab, handler_app)).map(|tab| tab.entry.clone()).collect();
        close_several_or_ask(&close_documents, &closed, handler_app)
    });
    CommandDispatcher::register(app, command, Some(close))?;
    let enabled_documents = documents.clone();
    let enablement = Rc::new(move |enabled_app: &App| enabled_documents.read(enabled_app).tabs().any(|tab| is_closed(&tab, enabled_app)));
    CommandDispatcher::set_enablement(app, id, enablement);
    Ok(())
}

/// Registers Close Other Tabs, which is enabled while there is more than one tab (DOCWELL-059).
fn register_close_others(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let close_documents = documents.clone();
    let close: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&close_documents, arguments, handler_app)?;
        with_plain_path(&close_documents, &path, handler_app, |well, plain, close_app| {
            let opened = well.read(close_app);
            let kept = find(opened, plain)?.path();
            let others: Vec<DocumentEntry> = opened.tabs().map(|tab| tab.entry).filter(|entry| entry.path() != kept).cloned().collect();
            close_several_or_ask(well, &others, close_app)
        })
    });
    CommandDispatcher::register(app, Command::new(CLOSE_OTHER_TABS, "Close Other Tabs").with_parameters(OPTIONAL_DOCUMENT_PARAMETERS), Some(close))?;
    let enabled_documents = documents.clone();
    CommandDispatcher::set_enablement(app, CLOSE_OTHER_TABS, Rc::new(move |enabled_app| enabled_documents.read(enabled_app).tabs().count() > 1));
    Ok(())
}

/// Registers Restore Closed Tab, which is enabled while there is one to restore (DOCWELL-060).
fn register_restore(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let restore_documents = documents.clone();
    let command = Command::new(RESTORE_CLOSED_TAB, "Restore Closed Tab").with_shortcut("Ctrl+K, Ctrl+Z").with_result_note(RESTORE_RESULT_NOTE);
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(move |_, handler_app| restore_closed_tab(&restore_documents, handler_app)))?;
    let enabled_documents = documents.clone();
    CommandDispatcher::set_enablement(app, RESTORE_CLOSED_TAB, Rc::new(move |enabled_app| enabled_documents.read(enabled_app).closed_tab().is_some()));
    Ok(())
}

/// Opens the file again whose tab was closed last, where the user was in it. Where its path leads only the disk knows, so for an agent that is looked up in the
/// background first: such an agent gets the number of a restoring that has started, not the news of a success. The file stays the next one while nobody has
/// found that the agent may use it.
///
/// # Errors
///
/// Returns that there is none, that it is closed by its name to the agent that wants it, or that no editor opens it.
fn restore_closed_tab(documents: &Entity<DocumentWell>, app: &mut App) -> Result<Option<u64>, String> {
    let next = documents.read(app).closed_tab().map(|tab| tab.path.clone()).ok_or_else(|| "No tab was closed.".to_owned())?;
    let access = FileAccess::now(app);
    access.check(&next, None).map_err(|_| CLOSED_TO_AGENT.to_owned())?;
    let (open_documents, allowed) = (documents.clone(), next.clone());
    open_if_allowed(&next, app, move |open_app| open_closed_tab(&open_documents, &allowed, open_app))?;
    Ok((!access.is_unrestricted()).then(|| documents.update(app, |well, _| well.next_restoring())))
}

/// Opens the file at `allowed` again when it is still the one whose tab was closed last. Another one may be closed to whoever wants this.
///
/// # Errors
///
/// Returns that another one is the next now, or that no editor opens it.
fn open_closed_tab(documents: &Entity<DocumentWell>, allowed: &Path, app: &mut App) -> Result<(), String> {
    if documents.read(app).closed_tab().is_none_or(|tab| tab.path != allowed) {
        return Err(OTHER_TAB_CLOSED.to_owned());
    }
    let Some(closed) = documents.update(app, |well, _| well.take_closed_tab()) else { return Ok(()) };
    activating(app, |open_app| {
        open_or_activate(documents, closed.path.clone(), OpenedAs::Ordinary, DocumentFocus::Moves, open_app)?;
        let opened = documents.read(open_app).find(&closed.path).cloned();
        if let (Some(entry), Some(place)) = (opened, closed.place) {
            entry.put_place(place, open_app);
        }
        Ok(())
    })
}

/// What a command does with the path of a file, or why it cannot.
type FileAct = fn(&Path, &mut App) -> Result<(), String>;

/// Registers the commands about the path of a document's file, which are enabled while a file is open (DOCWELL-061).
fn register_path_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let runs_programs = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);
    let commands: [(Command, FileAct); 2] = [
        (Command::new(COPY_FULL_PATH, "Copy Full Path").with_icon("copy"), |path, act_app| {
            copy_path(path, act_app);
            Ok(())
        }),
        (Command::new(OPEN_CONTAINING_FOLDER, "Open Containing Folder").with_agent_access(runs_programs), open_folder_of),
    ];
    for (command, act) in commands {
        let id = command.id;
        let act_documents = documents.clone();
        let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
            let path = document_path(&act_documents, arguments, handler_app)?;
            with_plain_path(&act_documents, &path, handler_app, move |well, plain, act_app| {
                let file = file_of(find(well.read(act_app), plain)?, act_app)?;
                act(&file, act_app)
            })
        });
        CommandDispatcher::register(app, command.with_parameters(OPTIONAL_DOCUMENT_PARAMETERS), Some(handler))?;
        let enabled_documents = documents.clone();
        let enablement = Rc::new(move |enabled_app: &App| enabled_documents.read(enabled_app).tabs().any(|tab| tab.entry.is_file_document()));
        CommandDispatcher::set_enablement(app, id, enablement);
    }
    Ok(())
}

/// Returns the open document at `path`, or that there is none.
fn find<'well>(documents: &'well DocumentWell, path: &Path) -> Result<&'well DocumentEntry, String> {
    documents.find(path).ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() }.to_string())
}

/// Returns the path of the file that `entry` shows, or that it shows none or is closed to the agent that asks.
fn file_of(entry: &DocumentEntry, app: &App) -> Result<PathBuf, String> {
    entry.check_access(app)?;
    if entry.is_file_document() { Ok(entry.path().to_path_buf()) } else { Err(format!("{} is not a file on the disk", entry.title(app))) }
}

/// Puts `path` on the clipboard, and says so in the status bar.
fn copy_path(path: &Path, app: &mut App) {
    let text = path.display().to_string();
    copy_to_clipboard(ClipboardItem::new_string(text.clone()), app);
    StatusMessage::set_naming_files(app, format!("Copied {text}"), vec![path.to_path_buf()], PATH_COPIED);
}

/// Shows the folder of the file at `path` in the file manager of the system. The status bar says so when that fails later.
///
/// # Errors
///
/// Returns that the file is in no folder, or that nothing can start programs here.
fn open_folder_of(path: &Path, app: &mut App) -> Result<(), String> {
    let folder = path.parent().ok_or_else(|| format!("{} is in no folder", path.display()))?.to_path_buf();
    let opening = FolderPrograms::open(app, FolderProgram::FileManager, vec![folder.clone()])?;
    app.spawn(async move |task_app| {
        if let Err(error) = opening.await {
            let message = format!("The folder cannot be opened: {error}.");
            task_app.update(|update_app| StatusMessage::set_naming_files(update_app, message, vec![folder], FOLDER_NOT_OPENED));
        }
    })
    .detach();
    Ok(())
}

/// Registers the commands that switch the settings of the rows of tabs (DOCWELL-062).
fn register_layout_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let layout_documents = documents.clone();
    let toggle_rows: CommandHandler = Rc::new(move |_, handler_app| {
        let wanted = match DocumentWell::tab_layout(handler_app) {
            TabLayout::SingleRow => TabLayout::MultipleRows,
            TabLayout::MultipleRows => TabLayout::SingleRow,
        };
        layout_documents.update(handler_app, |well, context| well.set_tab_layout(wanted, context));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SHOW_TABS_IN_MULTIPLE_ROWS, "Show Tabs in Multiple Rows"), Some(toggle_rows))?;
    let toggle_wheel: CommandHandler = Rc::new(|_, handler_app| {
        let is_on = SettingsRegistry::get(handler_app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS);
        SettingsRegistry::set(handler_app, &MOUSE_WHEEL_TOGGLES_MULTIPLE_ROWS, !is_on);
        Ok(())
    });
    let wheel_command = Command::new(TOGGLE_MULTIPLE_ROWS_WITH_MOUSE_WHEEL, "Toggle Multiple Rows with Mouse Wheel");
    CommandDispatcher::register(app, wheel_command, Some(toggle_wheel))
}
