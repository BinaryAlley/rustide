//! The [`IdentityForm`] type: what the dialog for the name and e-mail address of commits holds (GITBASE-043).

use gpui::App;
use rustide_user_interface::ModalDialog;
use serde_json::{Value, json};

use crate::{IdentityScope, operation_command::OperationCommand};

/// A commit that Git refused because it did not know the author, which the dialog tries again after saving the identity (GITBASE-043).
#[derive(Debug, Clone)]
pub(crate) struct PendingCommit {
    /// The command that attempted it: Commit All or Commit Staged.
    pub(crate) command: OperationCommand,
    /// The message that it was committed with.
    pub(crate) message: String,
}

/// What the open dialog for the name and e-mail address of commits is about, with or without a window (GITBASE-043). Its window only draws it.
#[derive(Debug)]
pub(crate) struct IdentityForm {
    /// The name typed.
    name: String,
    /// The e-mail address typed.
    email: String,
    /// Where Git keeps the name and e-mail address.
    scope: IdentityScope,
    /// The commit that is tried again after saving, when Git refused one for want of an author.
    retry: Option<PendingCommit>,
    /// The dialog's window, if there is a main window that it can open over.
    window: Option<ModalDialog>,
}

impl IdentityForm {
    /// Creates the form with empty fields, for all repositories and, when Git refused a commit, with `retry` to try again afterwards.
    pub(crate) fn new(retry: Option<PendingCommit>) -> Self {
        Self { name: String::new(), email: String::new(), scope: IdentityScope::AllRepositories, retry, window: None }
    }

    /// Returns the name typed.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Returns the e-mail address typed.
    pub(crate) fn email(&self) -> &str {
        &self.email
    }

    /// Returns where Git keeps the name and e-mail address.
    pub(crate) const fn scope(&self) -> IdentityScope {
        self.scope
    }

    /// Returns the commit that is tried again after saving, if there is one.
    pub(crate) const fn retry(&self) -> Option<&PendingCommit> {
        self.retry.as_ref()
    }

    /// Returns the dialog's window, if it has one.
    pub(crate) const fn window(&self) -> Option<ModalDialog> {
        self.window
    }

    /// Puts `name` in the field of the name.
    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// Puts `email` in the field of the e-mail address.
    pub(crate) fn set_email(&mut self, email: String) {
        self.email = email;
    }

    /// Chooses `scope` as where Git keeps the name and e-mail address.
    pub(crate) fn set_scope(&mut self, scope: IdentityScope) {
        self.scope = scope;
    }

    /// Remembers `retry` as the commit to try again after saving.
    pub(crate) fn set_retry(&mut self, retry: PendingCommit) {
        self.retry = Some(retry);
    }

    /// Keeps the dialog's window, to close it with the form.
    pub(crate) fn set_window(&mut self, window: Option<ModalDialog>) {
        self.window = window;
    }

    /// Returns the name and the e-mail address as Git gets them, without the spaces around them.
    ///
    /// # Errors
    ///
    /// Returns why one of them cannot be used, in a sentence: it is empty or not one line of text.
    pub(crate) fn values(&self) -> Result<(String, String), String> {
        Ok((identity_text(&self.name, "The name")?, identity_text(&self.email, "The e-mail address")?))
    }

    /// Returns why the dialog cannot be saved now, if it cannot.
    ///
    /// # Errors
    ///
    /// Returns why one of the fields cannot be used, in a sentence.
    pub(crate) fn check_can_save(&self) -> Result<(), String> {
        self.values().map(drop)
    }

    /// Closes the dialog's window, if it has one.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }

    /// Returns the dialog as state (GITBASE-043).
    pub(crate) fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "email": self.email,
            "scope": self.scope.name(),
            "isSaveEnabled": self.check_can_save().is_ok(),
        })
    }
}

/// Returns `value`, which is called `description`, without the spaces around it.
///
/// # Errors
///
/// Returns why the value cannot be used in Git's configuration, in a sentence: it is empty or holds a control character, such as a line break.
pub(crate) fn identity_text(value: &str, description: &str) -> Result<String, String> {
    if value.chars().any(char::is_control) {
        return Err(format!("{description} has to be a single line of text."));
    }
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("{description} is empty."));
    }
    Ok(value.to_owned())
}
