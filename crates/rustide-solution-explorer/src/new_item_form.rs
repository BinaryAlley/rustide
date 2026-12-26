//! The [`NewItemForm`] type.

use gpui::{App, Task};
use rustide_platform::ignores_letter_case;
use rustide_user_interface::{FileAccess, ModalDialog};
use rustide_workspace::NewItem;
use serde_json::{Value, json};

use crate::{file_operations::OUTSIDE_FOLDER, new_item_place::NewItemPlace};

/// What is said when something is to be added without a name.
const NO_NAME: &str = "Enter a name.";

/// What the open dialog for a new item is about, with or without a window (FILEOP-021, FILEOP-214). Its window only draws it.
#[derive(Debug)]
pub(crate) struct NewItemForm {
    /// Where the items go.
    place: NewItemPlace,
    /// The text in the box.
    name: String,
    /// The name that the dialog put in the box.
    first_name: String,
    /// What the text names, as long as it can be used.
    items: Vec<NewItem>,
    /// Why the text cannot be used.
    message: Option<String>,
    /// The task that asks the disk about the text, while one does.
    disk_check: Option<Task<()>>,
    /// The dialog's window, if there is a main window that it can open over.
    window: Option<ModalDialog>,
}

impl NewItemForm {
    /// Creates the form for new items at `place`, with `first_name` in the box.
    pub(crate) fn new(place: NewItemPlace, first_name: String) -> Self {
        let mut form = Self { place, name: String::new(), first_name: String::new(), items: Vec::new(), message: None, disk_check: None, window: None };
        form.set_first_name(first_name);
        form
    }

    /// Returns where the items go.
    pub(crate) const fn place(&self) -> &NewItemPlace {
        &self.place
    }

    /// Returns the text in the box.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Returns whether the text in the box is the one that the dialog put there (FILEOP-022).
    pub(crate) fn holds_first_name(&self) -> bool {
        self.name == self.first_name
    }

    /// Returns how long the part of the dialog's own name is that is selected at first: the name without its extension.
    pub(crate) fn first_name_stem(&self) -> usize {
        self.first_name.rfind('.').filter(|dot| *dot > 0).unwrap_or(self.first_name.len())
    }

    /// Returns what the text names.
    pub(crate) fn items(&self) -> &[NewItem] {
        &self.items
    }

    /// Returns why the text cannot be used, if it cannot.
    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Returns why nothing can be added now, if that is so: what the message says, or that the box is empty, which has no message (FILEOP-024).
    pub(crate) fn check_can_add(&self) -> Result<(), String> {
        match &self.message {
            Some(message) => Err(message.clone()),
            None if self.items.is_empty() => Err(NO_NAME.to_owned()),
            None => Ok(()),
        }
    }

    /// Puts `name` in the box as the one that the dialog proposes.
    pub(crate) fn set_first_name(&mut self, name: String) {
        self.first_name.clone_from(&name);
        self.set_name(name);
    }

    /// Puts `name` in the box, as the user does by typing, and checks what does not need the disk.
    pub(crate) fn set_name(&mut self, name: String) {
        self.disk_check = None;
        self.message = None;
        self.items.clear();
        if !name.trim().is_empty() {
            match parse_items(&name).and_then(|items| self.place.check(&items).map(|()| items)) {
                Ok(items) => self.items = items,
                Err(message) => self.message = Some(message),
            }
        }
        self.name = name;
    }

    /// Keeps `check`, which asks the disk about the text, until the text changes.
    pub(crate) fn follow_disk_check(&mut self, check: Task<()>) {
        self.disk_check = Some(check);
    }

    /// Shows `message`, so that nothing can be added until the text changes.
    pub(crate) fn refuse(&mut self, message: String) {
        self.message = Some(message);
    }

    /// Keeps the dialog's window, to close it with the form.
    pub(crate) const fn set_window(&mut self, window: Option<ModalDialog>) {
        self.window = window;
    }

    /// Closes the dialog's window, if it has one.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }

    /// Returns the dialog as state for whoever has `access` (FILEOP-214). Of one for a folder that they may not use they read neither which one it is nor what
    /// was typed (FILEOP-217).
    pub(crate) fn to_json_for(&self, access: &FileAccess) -> Value {
        let is_told = self.place.check_folder(access).is_ok();
        json!({
            "folder": if is_told { self.place.text() } else { OUTSIDE_FOLDER.to_owned() },
            "name": is_told.then_some(&self.name),
            "message": self.message.as_ref().filter(|_| is_told),
            "isAddEnabled": self.check_can_add().is_ok(),
        })
    }
}

/// Returns the items that `text` names.
///
/// # Errors
///
/// Returns why one of them cannot be used, as the sentence that the user sees.
pub(crate) fn parse_items(text: &str) -> Result<Vec<NewItem>, String> {
    NewItem::parse_list(text, ignores_letter_case()).map_err(|error| error.to_string())
}
