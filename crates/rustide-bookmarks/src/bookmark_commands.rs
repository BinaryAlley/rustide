//! The commands for the bookmark of a line, for all of them, and those that go from one to the next (BOOKMARK-001 to BOOKMARK-004, BOOKMARK-020 to
//! BOOKMARK-023).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{CommandDispatcher, DocumentWell, FileAccess, RegistrationError, StatusMessage, open_source};

use crate::{
    bookmark::{Bookmark, BookmarkId},
    bookmark_service::BookmarkService,
    bookmark_target::{BookmarkTarget, PLACE_PARAMETERS},
};

/// Sets a bookmark on a line, or removes the one there.
pub(crate) const TOGGLE: CommandId = CommandId::new("edit.toggle-bookmark");
/// Switches the bookmark of a line off, or on again.
const SWITCH: CommandId = CommandId::new("edit.enable-bookmark");
/// Switches all bookmarks off, or on when all of them are off.
pub(crate) const SWITCH_ALL: CommandId = CommandId::new("edit.enable-all-bookmarks");
/// Goes to the next bookmark.
pub(crate) const NEXT: CommandId = CommandId::new("edit.next-bookmark");
/// Goes to the previous bookmark.
pub(crate) const PREVIOUS: CommandId = CommandId::new("edit.previous-bookmark");
/// Goes to the next bookmark in the same folder.
pub(crate) const NEXT_IN_FOLDER: CommandId = CommandId::new("edit.next-bookmark-in-folder");
/// Goes to the previous bookmark in the same folder.
pub(crate) const PREVIOUS_IN_FOLDER: CommandId = CommandId::new("edit.previous-bookmark-in-folder");
/// Goes to the next bookmark in the active document.
const NEXT_IN_DOCUMENT: CommandId = CommandId::new("edit.next-bookmark-in-document");
/// Goes to the previous bookmark in the active document.
const PREVIOUS_IN_DOCUMENT: CommandId = CommandId::new("edit.previous-bookmark-in-document");

/// What a command says that finds no bookmark to go to.
const NONE_TO_GO_TO: &str = "There is no enabled bookmark to go to.";

/// What an agent is told that has switched all bookmarks it may use. It says the same whether there are others or not (BOOKMARK-061).
const OTHERS_STAY: &str = "Bookmarks in files outside the folders AI agents may use stay as they are, if there are any.";

/// Which way a command goes from one bookmark to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// To the next one.
    Forward,
    /// To the previous one.
    Backward,
}

/// Among which bookmarks a command looks for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    /// All of them.
    Everywhere,
    /// Those in the folder of the one that it counts from.
    Folder,
    /// Those in the active document.
    Document,
}

/// What the commands work on.
#[derive(Debug, Clone)]
struct BookmarkCommands {
    /// The bookmarks.
    service: Entity<BookmarkService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
}

impl BookmarkCommands {
    /// Sets a bookmark on the line `target`, or removes the one there.
    ///
    /// # Errors
    ///
    /// Returns that there is no such line, or no room for another bookmark.
    fn toggle(&self, target: &BookmarkTarget, app: &mut App) -> Result<(), String> {
        if let Some(id) = self.usable_on(target, app) {
            self.service.update(app, |this, context| this.remove(&[id], context));
            return Ok(());
        }
        let place = target.place(&self.documents, app)?;
        self.service.update(app, |this, context| this.set(&target.path, place, &target.access, context)).map(drop)
    }

    /// Switches the bookmark on the line `target` off, or on when it is off.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn switch(&self, target: &BookmarkTarget, app: &mut App) -> Result<(), String> {
        let id = self.usable_on(target, app).ok_or_else(|| format!("There is no bookmark on line {}.", target.line))?;
        self.service.update(app, |this, context| {
            let is_enabled = this.list().get(id).is_some_and(|bookmark| bookmark.is_enabled);
            this.set_enabled(&[id], !is_enabled, context);
        });
        Ok(())
    }

    /// Returns the bookmark on the line `target`, if whoever is behind the command may use it.
    fn usable_on(&self, target: &BookmarkTarget, app: &App) -> Option<BookmarkId> {
        let service = self.service.read(app);
        let id = service.list().on_line(&target.path, target.line)?;
        service.list().get(id).filter(|bookmark| service.may_use(bookmark, &target.access)).map(|_| id)
    }

    /// Returns the bookmark on the line of the caret.
    fn at_caret(&self, app: &App) -> Option<BookmarkId> {
        self.usable_on(&BookmarkTarget::at_caret(&self.documents, app).ok()??, app)
    }

    /// Switches all bookmarks off while one is on, and on otherwise, as far as whoever is behind this may use them.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn switch_all(&self, app: &mut App) -> Result<(), String> {
        let access = FileAccess::now(app);
        let service = self.service.read(app);
        let ids: Vec<BookmarkId> = service.list().all().filter(|(_, bookmark)| service.may_use(bookmark, &access)).map(|(id, _)| id).collect();
        if ids.is_empty() {
            return Err("There are no bookmarks.".to_owned());
        }
        let is_any_enabled = self.has_any(|bookmark| bookmark.is_enabled, app);
        self.service.update(app, |this, context| this.set_enabled(&ids, !is_any_enabled, context));
        if !access.is_unrestricted() {
            StatusMessage::set(app, OTHERS_STAY);
        }
        Ok(())
    }

    /// Returns whether there is a bookmark that whoever is behind this may use and that `is_wanted` says yes to.
    fn has_any(&self, is_wanted: impl Fn(&Bookmark) -> bool, app: &App) -> bool {
        let access = FileAccess::now(app);
        let service = self.service.read(app);
        service.list().all().any(|(_, bookmark)| is_wanted(bookmark) && service.may_use(bookmark, &access))
    }

    /// Returns the bookmark that the commands count from: the one on the line of the caret, or else the one that was gone to last (BOOKMARK-020).
    fn start(&self, app: &App) -> Option<BookmarkId> {
        self.at_caret(app).or_else(|| {
            let service = self.service.read(app);
            let last = service.last_visited()?;
            service.list().get(last).filter(|bookmark| service.may_use(bookmark, &FileAccess::now(app))).map(|_| last)
        })
    }

    /// Returns whether a command that looks in `area` finds a bookmark, without looking for the one that it goes to.
    fn finds_any(&self, area: Area, app: &App) -> bool {
        match area {
            Area::Everywhere => self.has_any(|bookmark| bookmark.is_enabled, app),
            Area::Folder => {
                let folder = self.start(app).and_then(|id| self.service.read(app).list().get(id)).map(|bookmark| bookmark.folder);
                self.has_any(|bookmark| bookmark.is_enabled && folder.is_none_or(|wanted| bookmark.folder == wanted), app)
            }
            Area::Document => self.in_document(Direction::Forward, app).is_some(),
        }
    }

    /// Returns the bookmark that is next in `direction` from the caret in the active document (BOOKMARK-022).
    fn in_document(&self, direction: Direction, app: &App) -> Option<BookmarkId> {
        let caret = BookmarkTarget::at_caret(&self.documents, app).ok()??;
        let service = self.service.read(app);
        let is_usable = |bookmark: &Bookmark| bookmark.is_enabled && service.may_use(bookmark, &caret.access);
        let lines: Vec<(BookmarkId, u32)> =
            service.list().in_file(&caret.path).filter(|(_, bookmark)| is_usable(bookmark)).map(|(id, bookmark)| (id, bookmark.place.line)).collect();
        let found = match direction {
            Direction::Forward => lines.iter().find(|(_, line)| *line > caret.line).or_else(|| lines.first()),
            Direction::Backward => lines.iter().rev().find(|(_, line)| *line < caret.line).or_else(|| lines.last()),
        };
        found.map(|(id, _)| *id)
    }

    /// Returns the bookmark that is next in `direction` in the order of the window, among those in `area` (BOOKMARK-020, BOOKMARK-021).
    fn neighbor(&self, direction: Direction, area: Area, app: &App) -> Option<BookmarkId> {
        if area == Area::Document {
            return self.in_document(direction, app);
        }
        let access = FileAccess::now(app);
        let (start, service) = (self.start(app), self.service.read(app));
        let folder = start.and_then(|id| service.list().get(id)).filter(|_| area == Area::Folder).map(|bookmark| bookmark.folder);
        let is_wanted =
            |bookmark: &Bookmark| bookmark.is_enabled && folder.is_none_or(|wanted| bookmark.folder == wanted) && service.may_use(bookmark, &access);
        let ordered = service.list().in_order();
        let (before, after) = match start.and_then(|id| ordered.iter().position(|(other, _)| *other == id)) {
            // The one that is counted from comes last, for when there is no other.
            Some(position) => match direction {
                Direction::Forward => ordered.split_at(position.saturating_add(1)),
                Direction::Backward => ordered.split_at(position),
            },
            None => ordered.split_at(0),
        };
        let mut candidates = after.iter().chain(before);
        let found = match direction {
            Direction::Forward => candidates.find(|(_, bookmark)| is_wanted(bookmark)),
            Direction::Backward => candidates.rev().find(|(_, bookmark)| is_wanted(bookmark)),
        };
        found.map(|(id, _)| *id)
    }

    /// Goes to the bookmark that is next in `direction` among those in `area`.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or why its file cannot be opened.
    fn go(&self, direction: Direction, area: Area, app: &mut App) -> Result<(), String> {
        let id = self.neighbor(direction, area, app).ok_or(NONE_TO_GO_TO)?;
        go_to_bookmark(&self.service, &self.documents, id, app)
    }
}

/// Goes to the bookmark `id` of `service` in one of `documents` (BOOKMARK-023).
///
/// # Errors
///
/// Returns that it is gone, or why its file cannot be opened.
pub(crate) fn go_to_bookmark(service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>, id: BookmarkId, app: &mut App) -> Result<(), String> {
    let bookmark = service.read(app).list().get(id).cloned().ok_or("There is no such bookmark.")?;
    open_source(documents, &bookmark.path, bookmark.place, app)?;
    service.update(app, |this, _| this.visit(id));
    Ok(())
}

/// Registers the commands for the bookmarks of `service`, which without arguments act at the caret of the active one of `documents`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_bookmark_commands(app: &mut App, service: &Entity<BookmarkService>, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    let commands = BookmarkCommands { service: service.clone(), documents: documents.clone() };
    register_line_commands(app, &commands)?;
    let switched = commands.clone();
    let switch_all = Command::new(SWITCH_ALL, "Enable All Bookmarks");
    CommandDispatcher::register(app, switch_all, Some(Rc::new(move |_, run_app| switched.switch_all(run_app))))?;
    let named = commands.clone();
    let label = move |asked_app: &App| {
        if named.has_any(|bookmark| bookmark.is_enabled, asked_app) { "Disable All Bookmarks".into() } else { "Enable All Bookmarks".into() }
    };
    CommandDispatcher::set_label(app, SWITCH_ALL, Rc::new(label));
    let counted = commands.clone();
    CommandDispatcher::set_enablement(app, SWITCH_ALL, Rc::new(move |asked_app| counted.has_any(|_| true, asked_app)));
    let going = [
        (Command::new(NEXT, "Next Bookmark").with_shortcut("Ctrl+B, N"), Direction::Forward, Area::Everywhere),
        (Command::new(PREVIOUS, "Previous Bookmark").with_shortcut("Ctrl+B, P"), Direction::Backward, Area::Everywhere),
        (Command::new(NEXT_IN_FOLDER, "Next Bookmark In Folder"), Direction::Forward, Area::Folder),
        (Command::new(PREVIOUS_IN_FOLDER, "Previous Bookmark In Folder"), Direction::Backward, Area::Folder),
        (Command::new(NEXT_IN_DOCUMENT, "Next Bookmark In Document"), Direction::Forward, Area::Document),
        (Command::new(PREVIOUS_IN_DOCUMENT, "Previous Bookmark In Document"), Direction::Backward, Area::Document),
    ];
    for (command, direction, area) in going {
        let (id, gone, asked) = (command.id, commands.clone(), commands.clone());
        CommandDispatcher::register(app, command, Some(Rc::new(move |_, run_app| gone.go(direction, area, run_app))))?;
        CommandDispatcher::set_enablement(app, id, Rc::new(move |asked_app| asked.finds_any(area, asked_app)));
    }
    Ok(())
}

/// Registers the commands for the bookmark of one line.
fn register_line_commands(app: &mut App, commands: &BookmarkCommands) -> Result<(), RegistrationError> {
    let toggled = commands.clone();
    let toggle = Command::new(TOGGLE, "Toggle Bookmark").with_shortcut("Ctrl+B, T").with_parameters(PLACE_PARAMETERS);
    CommandDispatcher::register(
        app,
        toggle,
        Some(Rc::new(move |arguments, run_app| toggled.toggle(&BookmarkTarget::of(arguments, &toggled.documents, run_app)?, run_app))),
    )?;
    let shown = commands.documents.clone();
    // In a document that is closed to an agent the command says so when it runs.
    CommandDispatcher::set_enablement(app, TOGGLE, Rc::new(move |asked_app| !matches!(BookmarkTarget::at_caret(&shown, asked_app), Ok(None))));
    let switched = commands.clone();
    let switch = Command::new(SWITCH, "Enable Bookmark").with_shortcut("Ctrl+B, E").with_parameters(PLACE_PARAMETERS);
    CommandDispatcher::register(
        app,
        switch,
        Some(Rc::new(move |arguments, run_app| switched.switch(&BookmarkTarget::of(arguments, &switched.documents, run_app)?, run_app))),
    )?;
    let named = commands.clone();
    let label = move |asked_app: &App| {
        let there = named.at_caret(asked_app).and_then(|id| named.service.read(asked_app).list().get(id));
        if there.is_some_and(|bookmark| bookmark.is_enabled) { "Disable Bookmark".into() } else { "Enable Bookmark".into() }
    };
    CommandDispatcher::set_label(app, SWITCH, Rc::new(label));
    let asked = commands.clone();
    CommandDispatcher::set_enablement(app, SWITCH, Rc::new(move |asked_app| asked.at_caret(asked_app).is_some()));
    Ok(())
}
