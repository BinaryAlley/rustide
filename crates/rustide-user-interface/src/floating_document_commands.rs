//! The commands that let documents float in windows of their own and bring them back into the document well (DOCWELL-070).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    ActiveTheme, CommandDispatcher, CommandHandler, DocumentEntry, DocumentWell, FloatingBounds, FloatingHost, Monitor,
    docking_commands::{USUAL_FLOATING_BOUNDS, bounds_from, named_monitor},
    document_commands::{activating, document_path, with_plain_path},
    floating_document::FloatingDocumentPlace,
};

/// Lets a document float in a window of its own, the active one by default: Window > Float, a double click on its tab or a drag out of the strip.
pub const FLOAT_DOCUMENT: CommandId = CommandId::new("window.float-document");
/// Lets every document of the well float.
pub const FLOAT_ALL_DOCUMENTS: CommandId = CommandId::new("window.float-all-documents");
/// Gives a floating document its tab in the well back.
pub const DOCK_DOCUMENT: CommandId = CommandId::new("window.dock-document");

/// The arguments that say where a document floats.
const PLACE_ARGUMENTS: [&str; 5] = ["x", "y", "width", "height", "monitor"];

/// The input of Float.
const FLOAT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of an open document, as the state shell.documents lists it; the active document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "x",
        description: "The left edge of the document's window on the screen, in logical pixels; in the main window where the state shell.docking says that floating windows are in it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "y",
        description: "The top edge of the document's window on the screen, in logical pixels; in the main window where the state shell.docking says that floating windows are in it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "width",
        description: "The width of the window, in logical pixels; that of the document well when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "height",
        description: "The height of the window, in logical pixels; that of the document well when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "monitor",
        description: "The monitor that the window opens on, as the state shell.documents names it for a floating document. x and y count in the logical pixels of this monitor. The monitor that the place is on when left out. Not where floating windows are in the main window.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of Dock.
const DOCK_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of an open document, as the state shell.documents lists it; the active document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "index",
        description: "The place of its tab in its document group, counted from 0 in tab order; that of a new tab when left out. A tab stays on its side of the boundary between pinned and unpinned tabs.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "group",
        description: "The document group that gets its tab, counted from 0 in the order of groups in the state shell.documents; the group with the focus when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers Float, Float All and Dock for the documents of `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_floating_document_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let float_documents = documents.clone();
    let float: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&float_documents, arguments, handler_app)?;
        let given = arguments.clone();
        with_plain_path(&float_documents, &path, handler_app, move |well, plain, float_app| {
            let floats_now = well.read(float_app).floating_place(plain).map(|floating| floating.place.clone());
            let is_placed = PLACE_ARGUMENTS.iter().any(|name| given.get(name).is_some());
            let place = place_from(&given, floats_now.as_ref(), well, float_app)?;
            activating(float_app, |activate_app| {
                let floated = well.update(activate_app, |opened, context| {
                    if is_placed || floats_now.is_none() {
                        opened.float(plain, place, context)?;
                    }
                    opened.activate(plain, context)
                });
                floated.map_err(|error| error.to_string())
            })
        })
    });
    CommandDispatcher::register(app, Command::new(FLOAT_DOCUMENT, "Float").with_parameters(FLOAT_PARAMETERS), Some(float))?;
    let all_documents = documents.clone();
    let float_all: CommandHandler = Rc::new(move |_, handler_app| float_every_document(&all_documents, handler_app));
    CommandDispatcher::register(app, Command::new(FLOAT_ALL_DOCUMENTS, "Float All"), Some(float_all))?;
    let docked_documents = documents.clone();
    let has_docked = move |enabled_app: &App| docked_documents.read(enabled_app).docked_tabs().next().is_some();
    CommandDispatcher::set_enablement(app, FLOAT_ALL_DOCUMENTS, Rc::new(has_docked));
    let dock_documents = documents.clone();
    let dock: CommandHandler = Rc::new(move |arguments, handler_app| {
        let path = document_path(&dock_documents, arguments, handler_app)?;
        let number = |name: &str| arguments.get(name).map(str::parse::<usize>).transpose().map_err(|_| format!("{name} must be a whole number"));
        let (index, group_index) = (number("index")?, number("group")?);
        with_plain_path(&dock_documents, &path, handler_app, move |well, plain, dock_app| {
            activating(dock_app, |activate_app| {
                let group = group_index.map(|place| well.read(activate_app).groups().at(place).ok_or_else(|| format!("there is no document group {place}")));
                let group = group.transpose()?;
                let docked = well.update(activate_app, |opened, context| {
                    opened.dock(plain, group, index, context)?;
                    opened.activate(plain, context)
                });
                docked.map_err(|error| error.to_string())
            })
        })
    });
    CommandDispatcher::register(app, Command::new(DOCK_DOCUMENT, "Dock").with_parameters(DOCK_PARAMETERS), Some(dock))
}

/// Lets every document of `documents` that has a tab in the well float, each a little to the right of and below the one before. The active one stays that.
///
/// # Errors
///
/// Returns that no document has a tab there.
fn float_every_document(documents: &Entity<DocumentWell>, app: &mut App) -> Result<(), String> {
    let paths: Vec<PathBuf> = documents.read(app).docked_tabs().map(|tab| tab.entry.path().to_path_buf()).collect();
    if paths.is_empty() {
        return Err("no document has a tab in the document well".to_owned());
    }
    let step = ActiveTheme::of(app).metrics.tool_window_title_height.get();
    let mut bounds = usual_bounds(documents, app);
    for path in paths {
        let place = FloatingDocumentPlace { bounds, monitor: None };
        documents.update(app, |well, context| well.float(&path, place, context)).map_err(|error| error.to_string())?;
        bounds = FloatingBounds { x: bounds.x + step, y: bounds.y + step, ..bounds };
    }
    // The window of the active document has the focus, whose tab is gone.
    let active = documents.read(app).active().map(|entry: &DocumentEntry| entry.path().to_path_buf());
    active.map_or(Ok(()), |path| documents.update(app, |well, context| well.activate(&path, context)).map_err(|error| error.to_string()))
}

/// Returns the place that `arguments` ask for. What they leave out is as where the document `floats_now`, or as usual.
///
/// # Errors
///
/// Returns what is wrong with an argument.
fn place_from(
    arguments: &CommandArguments,
    floats_now: Option<&FloatingDocumentPlace>,
    documents: &Entity<DocumentWell>,
    app: &App,
) -> Result<FloatingDocumentPlace, String> {
    if arguments.get("monitor").is_some() && documents.read(app).floating_host() == FloatingHost::MainWindow {
        return Err("monitor cannot be chosen here, because floating documents are inside the main window".to_owned());
    }
    let usual = floats_now.map_or_else(|| usual_bounds(documents, app), |place| place.bounds);
    let Some(Monitor { id, usable, .. }) = named_monitor(arguments, app)? else {
        let is_moved = arguments.get("x").is_some() || arguments.get("y").is_some();
        let monitor = floats_now.and_then(|place| place.monitor.clone()).filter(|_| !is_moved);
        return Ok(FloatingDocumentPlace { bounds: bounds_from(arguments, usual)?, monitor });
    };
    // What is left out is counted from the corner of the monitor that was named.
    let (left, top) = (f32::from(usable.left()) + USUAL_FLOATING_BOUNDS.x, f32::from(usable.top()) + USUAL_FLOATING_BOUNDS.y);
    Ok(FloatingDocumentPlace { bounds: bounds_from(arguments, FloatingBounds { x: left, y: top, ..usual })?, monitor: Some(id) })
}

/// Returns where a document floats when nobody says where: as large as the well, and moved from it by the height of a title bar (DOCWELL-068).
fn usual_bounds(documents: &Entity<DocumentWell>, app: &App) -> FloatingBounds {
    let step = ActiveTheme::of(app).metrics.tool_window_title_height.get();
    let drawn = documents.read(app).drawn_place().get();
    drawn.map_or(USUAL_FLOATING_BOUNDS, |well| FloatingBounds { x: well.x + step, y: well.y + step, ..well })
}
