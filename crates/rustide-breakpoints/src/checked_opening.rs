//! Opening the file of a breakpoint for whoever asks, who may be an agent (BREAKPOINT-055).

use std::{cell::RefCell, path::Path, rc::Rc};

use gpui::{App, Entity, Subscription};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, DocumentWell, FileAccess, StatusMessage, open_at_place};
use rustide_workspace::SourcePosition;

/// Calls `open` once it is sure that whoever is behind this now may use the file at `path`: at once for a person. Where the path of a file leads now only the
/// disk knows, and asking it takes time, so for an agent this goes on in the background, and the status bar says why nothing was opened.
///
/// # Errors
///
/// Returns why `open` failed when it was called at once.
pub(crate) fn open_if_allowed(path: &Path, app: &mut App, open: impl FnOnce(&mut App) -> Result<(), String> + 'static) -> Result<(), String> {
    let access = FileAccess::now(app);
    if access.is_unrestricted() {
        return open(app);
    }
    let (origin, checked) = (CommandDispatcher::origin(app), path.to_path_buf());
    let check = app.background_executor().spawn(async move { access.check_on_disk(&checked) });
    app.spawn(async move |task_app| {
        let outcome = check.await;
        task_app.update(|open_app| {
            if let Err(reason) = outcome.and_then(|()| CommandDispatcher::run_for(open_app, origin, open)) {
                StatusMessage::set(open_app, reason);
            }
        });
    })
    .detach();
    Ok(())
}

/// Opens the file at `path` in `documents` with the caret at `start`, if whoever is behind this may use it.
///
/// # Errors
///
/// Returns why nothing was opened.
pub(crate) fn open_source(documents: &Entity<DocumentWell>, path: &Path, start: SourcePosition, app: &mut App) -> Result<(), String> {
    let (well, opened) = (documents.clone(), path.to_path_buf());
    open_if_allowed(path, app, move |open_app| open_at_place(&well, &opened, Some(start..start), open_app))
}

/// Calls `then` once the document `entry` has its text: at once, or as soon as it is read, on behalf of whoever is behind this now. A document that closes
/// before never does.
pub(crate) fn when_loaded(entry: &DocumentEntry, app: &mut App, then: impl FnOnce(&mut App) + 'static) {
    if !entry.is_loading(app) {
        then(app);
        return;
    }
    let origin = CommandDispatcher::origin(app);
    let (loading, waiting) = (entry.clone(), Rc::new(RefCell::new(None::<Subscription>)));
    let (held, work) = (Rc::clone(&waiting), RefCell::new(Some(then)));
    let subscription = entry.observe(
        app,
        Rc::new(move |changed_app| {
            if loading.is_loading(changed_app) {
                return;
            }
            let Some(ready) = work.borrow_mut().take() else { return };
            let ended = held.borrow_mut().take();
            changed_app.defer(move |later_app| {
                drop(ended);
                CommandDispatcher::run_for(later_app, origin, ready);
            });
        }),
    );
    *waiting.borrow_mut() = Some(subscription);
}
