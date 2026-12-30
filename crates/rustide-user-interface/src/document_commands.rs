//! The commands that open, save, close and switch documents, and the `shell.documents` state.

use std::{
    fmt::Display,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{App, AppContext as _, Entity, Task};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_platform::{PathDestination, plain_path, plain_path_on_disk};

use crate::{
    CommandDispatcher, CommandHandler, DocumentEntry, DocumentError, DocumentFocus, DocumentWell, ExitWork, FileAccess, FileSentences,
    MaybeStartingCommandHandler, NavigationService, OpenedAs, PathDialog, StateRegistry, StatusMessage, TabLayout,
    changed_files::{changed_files, save_changed_files_by_file, show_saved},
    document_editors::{editor_for, open_document, set_main_document_well},
    document_tab_commands::register_document_tab_commands,
    failed_save::FailedSave,
    floating_document::DocumentArea,
    floating_document_commands::register_floating_document_commands,
    options_window::OptionsWindow,
    register_exit_work,
    save_service::{SaveService, changed_documents},
    saving_as::register_save_as,
    saving_before_closing::{close_or_ask, register_saving_questions},
    saving_documents::{FailedSaving, SavePurpose, save_documents_by_file},
};

/// File > Open > File... (Ctrl+O): opens a file in the editor registered for it.
pub const OPEN_FILE: CommandId = CommandId::new("file.open-file");
/// File > Save Selected Items (Ctrl+S): saves the active document, or what is selected in the tool window the user works in when
/// its items can be saved (FILECMD-020).
pub const SAVE: CommandId = CommandId::new("file.save");
/// File > Save All (Ctrl+Shift+S): saves every document with unsaved changes.
pub const SAVE_ALL: CommandId = CommandId::new("file.save-all");
/// File > Close: closes the active document as its close button does (FILECMD-046).
pub(crate) const CLOSE: CommandId = CommandId::new("file.close");
/// Closes a document, the active one by default (Ctrl+F4).
pub const CLOSE_DOCUMENT: CommandId = CommandId::new("window.close-document");
/// Activates the open document at a path: a click on its tab.
pub const ACTIVATE_DOCUMENT: CommandId = CommandId::new("window.activate-document");
/// Activates the next document in tab order (Ctrl+F6).
pub const NEXT_DOCUMENT: CommandId = CommandId::new("window.next-document");
/// Activates the previous document in tab order (Ctrl+Shift+F6).
pub const PREVIOUS_DOCUMENT: CommandId = CommandId::new("window.previous-document");
/// Pins a document's tab, or unpins it, the active document's by default.
pub const PIN_TAB: CommandId = CommandId::new("window.pin-tab");
/// Makes the preview an ordinary document: the first glyph of its tab, a double click on the tab or Ctrl+Alt+Home (DOCWELL-051).
pub const KEEP_TAB_OPEN: CommandId = CommandId::new("window.keep-tab-open");
/// Moves a document's tab to another place in the tab strip: a drag along the strip (DOCWELL-025).
pub const MOVE_TAB: CommandId = CommandId::new("window.move-tab");
/// Opens the list of every open document, or closes it when it is open: the tab list button (DOCWELL-016).
pub const TAB_LIST: CommandId = CommandId::new("window.tab-list");
/// Closes the tab list without changing anything: Esc or a click outside it (DOCWELL-033).
pub const CLOSE_TAB_LIST: CommandId = CommandId::new("window.close-tab-list");
/// Chooses a document from the tab list: a click on its row (DOCWELL-033).
pub const CHOOSE_FROM_TAB_LIST: CommandId = CommandId::new("window.choose-from-tab-list");
/// Lays the document tabs out in one row or in several: the mouse wheel over the tab strip (DOCWELL-034).
pub const SET_TAB_LAYOUT: CommandId = CommandId::new("window.set-tab-layout");
/// Hides the hint that the mouse wheel switches the tab layout: a click on the hint (DOCWELL-037).
pub const DISMISS_TAB_OVERFLOW_HINT: CommandId = CommandId::new("window.dismiss-tab-overflow-hint");

/// The status bar message once documents are saved.
pub(crate) const SAVED_MESSAGE: &str = "Item(s) Saved";

/// What an agent reads in the status bar when a person could not open a file that the agent may not use (FILECMD-053).
const NOT_OPENED: &str = "The file could not be opened.";

/// What an agent reads there when nobody could find out where the path of such a file leads (FILECMD-053).
const NOT_FOUND: &str = "The file could not be found.";

/// What an agent reads there when a person could not save such a file (FILECMD-053).
pub(crate) const NOT_SAVED: &str = "The file could not be saved.";

/// What the save commands tell an agent about where it reads how a save went (FILECMD-045).
pub const SAVE_RESULT_NOTE: &str = "\"Started\" means that the files are still being saved, and \"completed\" that nothing had to be saved. How the save went is read as state: shell.documents tells which documents still have unsaved changes, shell.status-bar has the message that all is saved or what could not be, and shell.question has the question that is asked before a file is written over that another program has changed.";

/// The input of File > Open > File...: without a path it asks for one with the platform's dialog.
const OPEN_FILE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "path", description: "The absolute path of the file to open.", kind: ParameterKind::Path, is_required: false },
    CommandParameter {
        name: "preview",
        description: "true to open the file in the preview tab, where the next preview takes its place until it is edited or kept; false, which is what counts when left out, for an ordinary tab.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that keeps the preview.
const KEEP_TAB_OPEN_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it; the preview when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of the commands that act on the active document unless told otherwise.
pub(crate) const OPTIONAL_DOCUMENT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it; the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of File > Save Selected Items.
const SAVE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document to save, as the state shell.documents lists it; the active document, or what is selected in the tool window in use, when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of the command that activates a document.
const DOCUMENT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it.",
    kind: ParameterKind::Path,
    is_required: true,
}];

/// The input of the command that moves a tab.
const MOVE_TAB_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of an open document, as the state shell.documents lists it.",
        kind: ParameterKind::Path,
        is_required: true,
    },
    CommandParameter {
        name: "index",
        description: "The place to move the tab to, counted from 0 in tab order; a tab stays on its side of the boundary between pinned and unpinned tabs.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of the command that opens the tab list.
const TAB_LIST_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The path of a floating document, whose window opens its list; the document well opens its own when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// The input of the command that lays the tabs out.
const TAB_LAYOUT_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "layout", description: "single-row or multiple-rows.", kind: ParameterKind::Text, is_required: true }];

/// How long Rustide waits for files that are being saved when it exits (EXITING-011).
const SAVING_PATIENCE: Duration = Duration::from_secs(10);

/// Registers the document commands, whose handlers act on `documents`, and the `shell.documents` state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or the state is already registered.
pub(crate) fn register_document_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    set_main_document_well(app, documents);
    let open_documents = documents.clone();
    let open: CommandHandler = Rc::new(move |arguments, handler_app| {
        if let Some(path) = arguments.get("path") {
            return open_path(&open_documents, Path::new(path), opened_as(arguments)?, handler_app);
        }
        prompt_and_open(&open_documents, handler_app)
    });
    CommandDispatcher::register(
        app,
        Command::new(OPEN_FILE, "File...").with_shortcut("Ctrl+O").with_icon("folder-open").with_parameters(OPEN_FILE_PARAMETERS),
        Some(open),
    )?;
    register_save_commands(app, documents)?;
    let finish = Rc::new(|finish_app: &mut App| {
        let saves = DocumentEntry::saves(finish_app);
        finish_app.background_spawn(async move {
            saves.finished().await;
            Ok(())
        })
    });
    register_exit_work(app, ExitWork { name: "Documents", limit: SAVING_PATIENCE, finish }).map_err(|_| CommandError::DuplicateId { id: SAVE })?;
    register_window_commands(app, documents)
}

/// Registers Save Selected Items, which is named after what it applies to (FILECMD-025) and enabled as the [`SaveService`] says (FILECMD-023), and Save All,
/// which is always enabled (FILECMD-031). The first saves the document at a path instead when it is given one (DOCWELL-063). An agent is told that a save has
/// started, never that it is complete (FILECMD-045).
fn register_save_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let service = SaveService::create(app, documents);
    let save_service = service.clone();
    let named_documents = documents.clone();
    let save: MaybeStartingCommandHandler = Rc::new(move |arguments, handler_app| {
        if let Some(path) = arguments.get("path").map(Path::new) {
            let named = named_documents.read(handler_app).find(path).map(|entry| entry.changed_by_commands(handler_app));
            return save_entry(named, path, handler_app);
        }
        let (entries, scope) = {
            let read_service = save_service.read(handler_app);
            (read_service.documents_to_save(handler_app), read_service.selected_changed_file_paths(handler_app))
        };
        let extra = save_changed_files_by_file(handler_app, Some(&scope));
        let number = SaveService::number_for_agent(&save_service, !entries.is_empty() || !extra.is_empty(), handler_app);
        start_saving_with(entries, &scope, extra, handler_app).map(|()| number)
    });
    let save_command =
        Command::new(SAVE, SaveService::LABEL).with_shortcut("Ctrl+S").with_icon("save").with_parameters(SAVE_PARAMETERS).with_result_note(SAVE_RESULT_NOTE);
    CommandDispatcher::register_maybe_starting(app, save_command, save)?;
    let label_service = service.clone();
    CommandDispatcher::set_label(app, SAVE, Rc::new(move |label_app| label_service.read(label_app).label(label_app)));
    let enabled_service = service.clone();
    CommandDispatcher::set_enablement(app, SAVE, Rc::new(move |enabled_app| enabled_service.read(enabled_app).can_save(enabled_app)));
    register_save_as(app, documents, &service)?;
    let save_all_documents = documents.clone();
    let save_all: MaybeStartingCommandHandler = Rc::new(move |_, handler_app| {
        let entries = changed_documents(&save_all_documents, handler_app);
        let files = changed_files(handler_app);
        let extra = save_changed_files_by_file(handler_app, None);
        let number = SaveService::number_for_agent(&service, !entries.is_empty() || !extra.is_empty(), handler_app);
        start_saving_with(entries, &files, extra, handler_app).map(|()| number)
    });
    let save_all_command = Command::new(SAVE_ALL, "Save All").with_shortcut("Ctrl+Shift+S").with_icon("save-all").with_result_note(SAVE_RESULT_NOTE);
    CommandDispatcher::register_maybe_starting(app, save_all_command, save_all)
}

/// Registers the commands that close, activate and pin documents, and the `shell.documents` state.
fn register_window_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let close_documents = documents.clone();
    let close: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&close_documents, arguments, handler_app)?;
        with_plain_path(&close_documents, &path, handler_app, close_or_ask)
    });
    CommandDispatcher::register(
        app,
        Command::new(CLOSE_DOCUMENT, "Close Document").with_shortcut("Ctrl+F4").with_icon("close").with_parameters(OPTIONAL_DOCUMENT_PARAMETERS),
        Some(close),
    )?;
    let active_documents = documents.clone();
    let close_active: CommandHandler = Rc::new(move |_, handler_app| {
        let path = document_path(&active_documents, &CommandArguments::default(), handler_app)?;
        close_or_ask(&active_documents, &path, handler_app)
    });
    CommandDispatcher::register(app, Command::new(CLOSE, "Close"), Some(close_active))?;
    let activate_documents = documents.clone();
    let activate: CommandHandler = Rc::new(move |arguments, handler_app| {
        with_plain_path(&activate_documents, argument_path(arguments), handler_app, |well, path, path_app| {
            activating(path_app, |activate_app| well.update(activate_app, |opened, context| opened.activate(path, context)).map_err(|error| error.to_string()))
        })
    });
    CommandDispatcher::register(app, Command::new(ACTIVATE_DOCUMENT, "Activate Document").with_parameters(DOCUMENT_PARAMETERS), Some(activate))?;
    for (id, label, shortcut, is_forward) in
        [(NEXT_DOCUMENT, "Next Document Window", "Ctrl+F6", true), (PREVIOUS_DOCUMENT, "Previous Document Window", "Ctrl+Shift+F6", false)]
    {
        let step_documents = documents.clone();
        let step: CommandHandler = Rc::new(move |_, handler_app| {
            activating(handler_app, |step_app| {
                step_documents.update(step_app, |well, context| well.activate_neighbor(is_forward, context)).map_err(|error| error.to_string())
            })
        });
        CommandDispatcher::register(app, Command::new(id, label).with_shortcut(shortcut), Some(step))?;
    }
    let pin_documents = documents.clone();
    let pin: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&pin_documents, arguments, handler_app)?;
        with_plain_path(&pin_documents, &path, handler_app, |well, plain, pin_app| {
            well.update(pin_app, |opened, context| opened.toggle_pinned(plain, context)).map_err(|error| error.to_string())
        })
    });
    CommandDispatcher::register(app, Command::new(PIN_TAB, "Pin Tab").with_icon("pin").with_parameters(OPTIONAL_DOCUMENT_PARAMETERS), Some(pin))?;
    register_keep_tab_open(app, documents)?;
    register_tab_strip_commands(app, documents)?;
    register_floating_document_commands(app, documents)?;
    register_document_tab_commands(app, documents)?;
    register_saving_questions(app)?;
    let state_documents = documents.clone();
    StateRegistry::register(
        app,
        "shell.documents",
        "The open documents in tab order, those that float in windows of their own after those with a tab in the document well: each one's path, title, whether it has or shows unsaved changes, the path of the document to save when these are in another one that it shows, as a comparison does, how its file on disk stands to it, whether it is pinned, the preview, active or hidden, the name of its tab's color or null when it has none, and its editor's own state, which for a document from a folder that is closed to agents has only the path and withheld, the reason; the documents with changes that only a comparison shows and that have no tab of their own; the pinned tabs in pin order; the rows of the context menu of the active document's tab; the tab layout, the rows of tabs as drawn and the hidden ones; whether the overflow hint shows; and the tab list, open or not, with its entries.",
        Rc::new(move |reader_app| state_documents.read(reader_app).to_json(reader_app)),
    )
    .map_err(|_| CommandError::DuplicateId { id: CommandId::new("shell.documents") })
}

/// Registers Keep Tab Open, which is enabled while there is a preview (DOCWELL-051).
fn register_keep_tab_open(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let keep_documents = documents.clone();
    let keep: CommandHandler = Rc::new(move |arguments, handler_app| {
        let Some(path) = arguments.get("path") else {
            return keep_documents.update(handler_app, DocumentWell::keep_preview).map_err(|error| error.to_string());
        };
        with_plain_path(&keep_documents, Path::new(path), handler_app, |well, plain, keep_app| {
            well.update(keep_app, |opened, context| opened.keep_open(plain, context)).map_err(|error| error.to_string())
        })
    });
    let command =
        Command::new(KEEP_TAB_OPEN, "Keep Tab Open").with_shortcut("Ctrl+Alt+Home").with_icon("keep-tab-open").with_parameters(KEEP_TAB_OPEN_PARAMETERS);
    CommandDispatcher::register(app, command, Some(keep))?;
    let enabled_documents = documents.clone();
    CommandDispatcher::set_enablement(app, KEEP_TAB_OPEN, Rc::new(move |enabled_app| enabled_documents.read(enabled_app).has_preview()));
    Ok(())
}

/// Registers the commands of the tab strip: moving a tab, the tab list, the tab layout and the overflow hint.
fn register_tab_strip_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let move_documents = documents.clone();
    let move_tab: CommandHandler = Rc::new(move |arguments, handler_app| {
        let index = arguments.get("index").unwrap_or_default().parse::<usize>().map_err(|_| "index must be a whole number".to_owned())?;
        with_plain_path(&move_documents, argument_path(arguments), handler_app, move |well, path, move_app| {
            well.update(move_app, |opened, context| opened.move_tab(path, index, context)).map_err(|error| error.to_string())
        })
    });
    CommandDispatcher::register(app, Command::new(MOVE_TAB, "Move Tab").with_parameters(MOVE_TAB_PARAMETERS), Some(move_tab))?;
    let list_documents = documents.clone();
    let tab_list: CommandHandler = Rc::new(move |arguments, handler_app| {
        let Some(path) = arguments.get("path") else {
            return list_documents.update(handler_app, DocumentWell::toggle_tab_list).map_err(|error| error.to_string());
        };
        with_plain_path(&list_documents, Path::new(path), handler_app, |well, plain, list_app| {
            let area = well.read(list_app).area_of(plain).unwrap_or_else(|| DocumentArea::Group(well.read(list_app).focused_group()));
            well.update(list_app, |opened, context| opened.toggle_tab_list_of(area, context)).map_err(|error| error.to_string())
        })
    });
    let command = Command::new(TAB_LIST, "Tab List").with_shortcut("Ctrl+Alt+Down Arrow").with_icon("dropdown-arrow").with_parameters(TAB_LIST_PARAMETERS);
    CommandDispatcher::register(app, command, Some(tab_list))?;
    let close_documents = documents.clone();
    let close_list: CommandHandler = Rc::new(move |_, handler_app| {
        close_documents.update(handler_app, DocumentWell::close_tab_list);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLOSE_TAB_LIST, "Close Tab List"), Some(close_list))?;
    let choose_documents = documents.clone();
    let choose: CommandHandler = Rc::new(move |arguments, handler_app| {
        with_plain_path(&choose_documents, argument_path(arguments), handler_app, |well, path, path_app| {
            activating(path_app, |choose_app| {
                well.update(choose_app, |opened, context| opened.choose_from_tab_list(path, context)).map_err(|error| error.to_string())
            })
        })
    });
    CommandDispatcher::register(app, Command::new(CHOOSE_FROM_TAB_LIST, "Choose from Tab List").with_parameters(DOCUMENT_PARAMETERS), Some(choose))?;
    let layout_documents = documents.clone();
    let set_layout: CommandHandler = Rc::new(move |arguments, handler_app| {
        let name = arguments.get("layout").unwrap_or_default();
        let layout = TabLayout::from_name(name).ok_or_else(|| format!("{name} is not a tab layout; write single-row or multiple-rows"))?;
        layout_documents.update(handler_app, |well, context| well.set_tab_layout(layout, context));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SET_TAB_LAYOUT, "Set Tab Layout").with_parameters(TAB_LAYOUT_PARAMETERS), Some(set_layout))?;
    let hint_documents = documents.clone();
    let dismiss: CommandHandler = Rc::new(move |_, handler_app| {
        hint_documents.update(handler_app, DocumentWell::dismiss_overflow_hint);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(DISMISS_TAB_OVERFLOW_HINT, "Dismiss Tab Overflow Hint"), Some(dismiss))
}

/// Returns whether `arguments` ask for a preview (DOCWELL-055), or that they ask for neither one nor an ordinary tab.
fn opened_as(arguments: &CommandArguments) -> Result<OpenedAs, String> {
    match arguments.get("preview") {
        None | Some("false") => Ok(OpenedAs::Ordinary),
        Some("true") => Ok(OpenedAs::Preview),
        Some(other) => Err(format!("{other} is neither true nor false")),
    }
}

/// Opens the file at `path` in the editor registered for it, as `opened_as` says, or activates its tab when it is open already, and
/// records the jump to it (NAVHIST-020).
fn open_path(documents: &Entity<DocumentWell>, path: &Path, opened_as: OpenedAs, app: &mut App) -> Result<(), String> {
    with_plain_path(documents, path, app, move |well, plain, path_app| {
        activating(path_app, |open_app| open_or_activate(well, plain.to_path_buf(), opened_as, DocumentFocus::Moves, open_app))
    })
}

/// Runs `action` with `documents` and with `path` written plainly, so that every way to write the path of a file means the same document, which is shown and
/// saved under a path without `..`. A command that is given the path of a document comes here first.
///
/// Where only the disk can tell what `..` means ([`plain_path`]), `action` runs once a background thread has looked, on behalf of whoever asked for it. The
/// status bar then says why it failed, as its outcome comes too late for the command's. For an agent the disk is asked only about what its folders hold by name
/// and about documents that are open (MCPOPTIONS-062).
///
/// # Errors
///
/// Returns why `action` failed, if it ran at once, and why an agent may not use the path.
pub(crate) fn with_plain_path(
    documents: &Entity<DocumentWell>,
    path: &Path,
    app: &mut App,
    action: impl FnOnce(&Entity<DocumentWell>, &Path, &mut App) -> Result<(), String> + 'static,
) -> Result<(), String> {
    if let Some(plain) = plain_path(path) {
        return action(documents, &plain, app);
    }
    let is_open = PathDestination::by_name(path).path().is_some_and(|named| documents.read(app).find(named).is_some());
    if !is_open {
        FileAccess::now(app).check(path, None)?;
    }
    let well = documents.clone();
    ask_the_disk(path.to_path_buf(), app, move |plain, found_app| action(&well, plain, found_app));
    Ok(())
}

/// Runs `action` with `path` written plainly, once a background thread has looked at the disk for it.
fn ask_the_disk(path: PathBuf, app: &mut App, action: impl FnOnce(&Path, &mut App) -> Result<(), String> + 'static) {
    let asked = path.clone();
    let looking = app.background_executor().spawn(async move { plain_path_on_disk(&asked) });
    let origin = CommandDispatcher::origin(app);
    app.spawn(async move |task_app| {
        let found = looking.await;
        task_app.update(|action_app| {
            let outcome = if let Some(plain) = found {
                CommandDispatcher::run_for(action_app, origin, |origin_app| action(&plain, origin_app))
            } else {
                let reason = format!("{} leads nowhere: its links lead to each other, or cannot be read", path.display());
                Err(CommandDispatcher::reason_naming_files(action_app, reason, vec![path], NOT_FOUND))
            };
            if let Err(message) = outcome {
                CommandDispatcher::tell_reason(action_app, message);
            }
        });
    })
    .detach();
}

/// Opens the file at `path` in the editor registered for it, in the tab that `opened_as` says, or activates its tab when it is open already, which keeps a
/// preview unless it is opened as one again (DOCWELL-051), with the focus as `focus` says. The caller
/// records the jump ([`activating`]) and writes the path plainly ([`with_plain_path`]). Every way to open a file comes here, so this is where a file that is
/// closed to an agent is refused to it (GITBASE-098, MCPOPTIONS-054). A file that the user has open can be read, so an agent may go to it.
pub(crate) fn open_or_activate(
    documents: &Entity<DocumentWell>,
    path: PathBuf,
    opened_as: OpenedAs,
    focus: DocumentFocus,
    app: &mut App,
) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("{} is not an absolute path", path.display()));
    }
    let is_open_and_refused = documents.read(app).find(&path).map(|entry| entry.is_refused(app));
    if is_open_and_refused == Some(false) {
        let activated = documents.update(app, |well, context| {
            if opened_as == OpenedAs::Ordinary {
                well.keep_open(&path, context)?;
            }
            well.activate_with_focus(&path, focus, context)
        });
        return activated.map_err(|error| error.to_string());
    }
    FileAccess::now(app).check(&path, None)?;
    let Some(factory) = editor_for(app, &path) else {
        let reason = DocumentError::NoEditor { path: path.display().to_string() }.to_string();
        return Err(CommandDispatcher::reason_naming_files(app, reason, vec![path], NOT_OPENED));
    };
    if is_open_and_refused == Some(true) {
        // What is open shows only why an agent may not read the file.
        documents.update(app, |well, context| well.close(&path, context)).map_err(|error| error.to_string())?;
    }
    let entry = (factory.open)(path, app);
    documents.update(app, |well, context| well.open_as(entry, opened_as, focus, context));
    Ok(())
}

/// Runs `activate`, which opens or activates a document, and records the jump from where the user was to that
/// document's caret in the navigation history (NAVHIST-020).
pub(crate) fn activating(app: &mut App, activate: impl FnOnce(&mut App) -> Result<(), String>) -> Result<(), String> {
    let left = NavigationService::global(app).and_then(|service| service.read(app).place_here(app));
    activate(app)?;
    NavigationService::record_document_activation(app, left);
    Ok(())
}

/// Asks for a file with the platform's open dialog and opens the one chosen, for whoever wanted the dialog.
///
/// # Errors
///
/// Returns that an agent wants the dialog while the options window is open (OPTIONS-005).
fn prompt_and_open(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    OptionsWindow::check_may_open_dialog(CommandDispatcher::origin(app), app)?;
    let chosen_documents = documents.clone();
    PathDialog::File("Open").ask(app, move |path, open_app| open_path(&chosen_documents, &path, OpenedAs::Ordinary, open_app));
    Ok(())
}

/// Starts saving every one of `documents` with unsaved changes, as Save All does (FILECMD-030), for a feature that works with the files on disk, such as a
/// build (BUILD-020). New documents without a file are left alone, since those programs cannot see them. The status bar shows how it went. The returned task
/// ends with the saving, with the message for the status bar when a file could not be saved; dropping it can stop what is not saved yet. A document that is
/// closed to the agent that wants this is not saved, and the message says so.
///
/// When another program has changed the file of one of them, the user is asked first, and the task ends only after the answer. An agent that answers for the
/// user needs what `purpose` says too. After Cancel the task ends with which files were not saved (OUTSIDE-041).
pub fn save_changed_documents(documents: &Entity<DocumentWell>, purpose: SavePurpose, app: &mut App) -> Task<Result<(), String>> {
    let saving = save_changed_documents_before_work(documents, purpose, app);
    app.spawn(async move |_| saving.await.map(drop).map_err(|reason| reason.message().unwrap_or_default()))
}

/// Starts saving as [`save_changed_documents`] does, for a feature that does something afterwards that an agent may not simply do, such as starting a program.
/// The task ends with the one on whose behalf that goes on: whoever wanted it, or the agent that answered a question of a person about the saving (BUILD-074).
/// Otherwise it ends with why something was not saved, which tells each reader only what they may know. The feature shows it with
/// [`StatusMessage::set_about_files`] and its states with [`FileSentences::message_for`] (FILECMD-053).
pub fn save_changed_documents_before_work(documents: &Entity<DocumentWell>, purpose: SavePurpose, app: &mut App) -> Task<Result<CommandOrigin, FileSentences>> {
    let entries = changed_documents(documents, app).into_iter().filter(DocumentEntry::is_file_document).collect();
    let extra = save_changed_files_by_file(app, None);
    save_entries_and_files(entries, purpose, extra, app)
}

/// Starts saving the open document at `path` when it has unsaved changes, as Save does for the active document (FILECMD-021, FILECMD-024), for a feature that
/// shows the file of another document, such as a peek view (PEEK-028). The status bar shows how it went. For an agent it returns the number of the save while
/// there is something to write, with which the feature's command has to say that it has started, with [`SAVE_RESULT_NOTE`] in its description (FILECMD-045).
///
/// # Errors
///
/// Returns why nothing is saved: no document at `path` is open, or it is closed to the agent that wants this.
pub fn save_document(path: &Path, app: &mut App) -> Result<Option<u64>, String> {
    save_entry(open_document(app, path), path, app)
}

/// Starts saving `entry`, which was found at `path`, when it has unsaved changes, as [`save_document`] says.
///
/// # Errors
///
/// Returns why nothing is saved: no document was found, or it is closed to the agent that wants this.
fn save_entry(entry: Option<DocumentEntry>, path: &Path, app: &mut App) -> Result<Option<u64>, String> {
    let entry = entry.ok_or_else(|| DocumentError::NotOpen { path: path.display().to_string() }.to_string())?;
    let changed: Vec<DocumentEntry> = Some(entry).filter(|open| open.is_dirty(app)).into_iter().collect();
    let number = SaveService::global(app).and_then(|service| SaveService::number_for_agent(&service, !changed.is_empty(), app));
    start_saving_with(changed, &[], Vec::new(), app).map(|()| number)
}

/// Starts saving `entries` and the changed files `files` of other features, whose saving those have started as `extra`, and reports what the access of
/// whoever runs the command leaves out.
///
/// # Errors
///
/// Returns which of the documents and files the agent that runs the command may not save, and why: each once, the files by their names (MCPOPTIONS-054,
/// BUILDCONFIG-054). The others are saved all the same.
fn start_saving_with(entries: Vec<DocumentEntry>, files: &[PathBuf], extra: Vec<Task<Result<(), Vec<FailedSave>>>>, app: &mut App) -> Result<(), String> {
    let access = FileAccess::now(app);
    let mut refused: Vec<String> =
        entries.iter().filter_map(|entry| entry.check_access(app).err().map(|refusal| save_failure_message(entry.full_name(app), &refusal))).collect();
    for message in files.iter().filter_map(|path| access.check(path, None).err().map(|refusal| save_failure_message(path.display(), &refusal))) {
        // A file can be an open document as well.
        if !refused.contains(&message) {
            refused.push(message);
        }
    }
    save_entries_and_files(entries, SavePurpose::SAVING, extra, app).detach();
    if refused.is_empty() { Ok(()) } else { Err(refused.join("; ")) }
}

/// Starts saving `entries` and then the other features' changed files as `extra`, and shows in the status bar when they are saved, or which could not be
/// and why (FILECMD-035). With nothing to save it shows nothing (FILECMD-024, FILECMD-031). The returned task ends with the same message when something could
/// not be saved. Documents that were not saved because the user chose Cancel make it end with a message too, which only the caller shows, if anything waited.
/// Otherwise it ends with the one on whose behalf things go on.
fn save_entries_and_files(
    entries: Vec<DocumentEntry>,
    purpose: SavePurpose,
    extra: Vec<Task<Result<(), Vec<FailedSave>>>>,
    app: &mut App,
) -> Task<Result<CommandOrigin, FileSentences>> {
    let origin = CommandDispatcher::origin(app);
    if entries.is_empty() && extra.is_empty() {
        return Task::ready(Ok(origin));
    }
    let has_files = !extra.is_empty();
    let is_waited_for = purpose.is_waited_for();
    let saving = save_documents_by_file(entries.clone(), purpose, app);
    app.spawn(async move |task_app| {
        let saved = saving.await;
        let mut failures = Vec::new();
        for task in extra {
            if let Err(mut failed) = task.await {
                failures.append(&mut failed);
            }
        }
        let is_any_saved = has_files || saved.as_ref().is_ok_and(|documents| documents.is_any_saved);
        let responsible = saved.as_ref().map_or(origin, |documents| documents.origin);
        let cancelled = match saved {
            Ok(_) => None,
            Err(FailedSaving::Cancelled(failure)) => Some(failure),
            Err(FailedSaving::Failed(mut failed)) => {
                failed.append(&mut failures);
                failures = failed;
                None
            }
        };
        if !failures.is_empty() {
            if !is_waited_for {
                let message = FailedSave::join(&failures);
                task_app.update(|status_app| show_failed_saves(message, &entries, (origin, has_files), status_app));
            }
            let reason = FailedSave::into_sentences(failures, task_app).await;
            if is_waited_for {
                task_app.update(|status_app| StatusMessage::set_about_files(status_app, reason.clone()));
            }
            return Err(reason);
        }
        if let Some(failure) = cancelled {
            return Err(FailedSave::into_sentences(vec![failure], task_app).await);
        }
        if is_any_saved {
            task_app.update(show_saved);
        }
        Ok(responsible)
    })
}

/// Shows `message` in the status bar, which names those of `entries` that could not be saved for `origin`, and, if it `has_files`, the changed files of other
/// features. They still have their changes. An agent that may not use all of them reads a text that names none (FILECMD-053).
pub(crate) fn show_failed_saves(message: String, entries: &[DocumentEntry], (origin, has_files): (CommandOrigin, bool), app: &mut App) {
    // A message for an agent has no title of a document without a file in it, but one for a person has.
    let has_title = !matches!(origin, CommandOrigin::Agent(_));
    let is_named = |entry: &&DocumentEntry| entry.is_dirty(app) && (entry.is_file_document() || has_title);
    let mut files: Vec<PathBuf> = entries.iter().filter(is_named).map(|entry| entry.path().to_path_buf()).collect();
    if has_files {
        files.extend(changed_files(app));
    }
    StatusMessage::set_naming_files(app, message, files, NOT_SAVED);
}

/// Returns the status bar message saying that the document `name` could not be saved, and why: `error`.
pub(crate) fn save_failure_message(name: impl Display, error: &str) -> String {
    format!("{name} could not be saved: {error}")
}

/// Returns the path the `path` argument names, which is empty when it is left out.
fn argument_path(arguments: &CommandArguments) -> &Path {
    Path::new(arguments.get("path").unwrap_or_default())
}

/// Returns the path the `path` argument names, or the active document's when it is left out.
pub(crate) fn document_path(documents: &Entity<DocumentWell>, arguments: &CommandArguments, app: &App) -> Result<PathBuf, String> {
    match arguments.get("path") {
        Some(path) => Ok(PathBuf::from(path)),
        None => documents.read(app).active().map(|entry| entry.path().to_path_buf()).ok_or_else(|| DocumentError::NoDocument.to_string()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/document_commands.rs"]
mod tests;
