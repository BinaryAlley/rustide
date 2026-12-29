//! The dialog for the name and e-mail address of commits (GITBASE-043): its commands, and what [`GitService`] does with it.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, DialogError, MaybeStartingCommandHandler, ModalDialog};
use serde_json::Value;

use crate::{
    GitService,
    commit_messages::committed_text,
    git_commands::NEEDS_COMMIT,
    git_service::handler,
    identity_dialog::IdentityDialog,
    identity_form::{IdentityForm, PendingCommit},
    operation_command::{OperationCommand, identity_scope_from_text},
    saving_before_operation::WantedOperation,
};

/// Opens the dialog for the name and e-mail address of commits when no commit was refused (GITBASE-043).
pub(crate) const OPEN_IDENTITY_DIALOG: CommandId = CommandId::new("git.open-identity-dialog");

/// Puts a name in the dialog (GITBASE-043).
pub(crate) const SET_IDENTITY_NAME: CommandId = CommandId::new("git.set-identity-name");

/// Puts an e-mail address in the dialog (GITBASE-043).
pub(crate) const SET_IDENTITY_EMAIL: CommandId = CommandId::new("git.set-identity-email");

/// Chooses where Git keeps the name and e-mail address in the dialog (GITBASE-043).
pub(crate) const SET_IDENTITY_SCOPE: CommandId = CommandId::new("git.set-identity-scope");

/// Saves the name and e-mail address and tries the commit again (GITBASE-043).
pub(crate) const CONFIRM_IDENTITY: CommandId = CommandId::new("git.confirm-identity");

/// Closes the dialog for the name and e-mail address without writing anything (GITBASE-043).
pub(crate) const CANCEL_IDENTITY: CommandId = CommandId::new("git.cancel-identity");

/// What the commands of the dialog say while it is closed.
const NO_DIALOG: &str = "The dialog for the name and e-mail address is not open.";

/// What the dialog of the name and e-mail address says when a command of it cannot start (GITBASE-043).
const NOT_STARTED: &str = "The name and e-mail address could not be saved.";

/// The input of [`SET_IDENTITY_NAME`].
const NAME: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The name that your commits show.", kind: ParameterKind::Text, is_required: true }];

/// The input of [`SET_IDENTITY_EMAIL`].
const EMAIL: &[CommandParameter] =
    &[CommandParameter { name: "email", description: "The e-mail address that your commits show.", kind: ParameterKind::Text, is_required: true }];

/// The input of [`SET_IDENTITY_SCOPE`].
const SCOPE: &[CommandParameter] = &[CommandParameter {
    name: "scope",
    description: "Where Git stores the name and e-mail address: all for every repository, or repository for this repository only.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// What Git keeps about the dialog for the name and e-mail address of commits (GITBASE-043).
#[derive(Debug, Default)]
pub(crate) struct IdentityState {
    /// The form of the open dialog, if it is open.
    pub(crate) form: Option<IdentityForm>,
    /// The commit that Git refused because it did not know the author, until the state after it is taken over.
    pub(crate) refused_commit: Option<PendingCommit>,
    /// The commit that the operation that runs attempted, while it is a commit.
    pub(crate) running_commit: Option<PendingCommit>,
    /// The commit that waits for the name and e-mail address to be written and then starts.
    pub(crate) retry: Option<IdentityRetry>,
}

/// A commit that waits for the name and e-mail address to be written (GITBASE-043).
#[derive(Debug)]
pub(crate) struct IdentityRetry {
    /// The number of the operation that writes the name and e-mail address.
    pub(crate) identity_operation: u64,
    /// What to do when it succeeded: the commit that was refused before, with its message.
    pub(crate) wanted: WantedOperation,
}

/// Registers the commands of the dialog for the name and e-mail address of commits (GITBASE-043).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_identity_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(OPEN_IDENTITY_DIALOG, "Set Name and E-mail Address...");
    CommandDispatcher::register(app, open, Some(handler(service, |this, _, context| this.open_identity_dialog(context))))?;
    let set_name = Command::new(SET_IDENTITY_NAME, "Set Identity Name").with_parameters(NAME);
    let name = handler(service, |this, arguments, context| this.set_identity_name(arguments.get("name").unwrap_or_default(), context));
    CommandDispatcher::register(app, set_name, Some(name))?;
    let set_email = Command::new(SET_IDENTITY_EMAIL, "Set Identity E-mail Address").with_parameters(EMAIL);
    let email = handler(service, |this, arguments, context| this.set_identity_email(arguments.get("email").unwrap_or_default(), context));
    CommandDispatcher::register(app, set_email, Some(email))?;
    let set_scope = Command::new(SET_IDENTITY_SCOPE, "Set Identity Scope").with_parameters(SCOPE);
    let scope = handler(service, |this, arguments, context| this.set_identity_scope(arguments.get("scope").unwrap_or_default(), context));
    CommandDispatcher::register(app, set_scope, Some(scope))?;
    let confirm = Command::new(CONFIRM_IDENTITY, "Save and Commit").with_agent_access(NEEDS_COMMIT);
    let started = service.downgrade();
    let confirm_handler: MaybeStartingCommandHandler =
        Rc::new(move |_, handler_app| started.update(handler_app, GitService::confirm_identity).unwrap_or_else(|error| Err(error.to_string())));
    CommandDispatcher::register_maybe_starting(app, confirm, confirm_handler)?;
    let cancel = Command::new(CANCEL_IDENTITY, "Cancel Identity");
    CommandDispatcher::register(app, cancel, Some(handler(service, |this, _, context| this.cancel_identity(context))))?;
    Ok(())
}

impl GitService {
    /// Returns the dialog as state (GITBASE-043), or null while it is closed.
    pub(crate) fn identity_state(&self) -> Value {
        self.identity.form.as_ref().map_or(Value::Null, IdentityForm::to_json)
    }

    /// Shows the dialog for the name and e-mail address of commits, opening it when it is closed and bringing the open one to the front. `retry` is the commit
    /// that Git refused for want of an author, when that is why the dialog opens (GITBASE-043).
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). Nothing has changed then.
    fn show_identity_dialog(&mut self, retry: Option<PendingCommit>, context: &mut Context<'_, Self>) -> Result<(), DialogError> {
        if let Some(form) = &mut self.identity.form {
            if let Some(retry) = retry {
                form.set_retry(retry);
            }
            if let Some(window) = form.window() {
                window.bring_to_front(context);
            }
            context.notify();
            return Ok(());
        }
        let window = IdentityDialog::open(&context.entity(), context)?;
        let mut form = IdentityForm::new(retry);
        form.set_window(window);
        self.identity.form = Some(form);
        context.notify();
        Ok(())
    }

    /// Shows the dialog for the commit `pending`, which Git refused for want of an author, unless `origin`, who started the commit, may not open a dialog
    /// now (GITBASE-043, OPTIONS-005). The commit stays refused then, as the bar says.
    pub(crate) fn show_identity_dialog_after_refusal(&mut self, origin: CommandOrigin, pending: PendingCommit, context: &mut Context<'_, Self>) {
        // The commit ended later than its command, so the dialog is asked for on behalf of the one who ran that command.
        let allowed = CommandDispatcher::run_for(context, origin, |app| ModalDialog::check_can_open(app));
        if let Err(error) = allowed.and_then(|()| self.show_identity_dialog(Some(pending), context)) {
            tracing::info!(%error, "the dialog for the author of commits stays closed");
        }
    }

    /// Opens the dialog for the name and e-mail address of commits when no commit was refused (GITBASE-043).
    fn open_identity_dialog(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.identity.form.is_none() {
            self.check_command(OperationCommand::SetIdentity, context)?;
        }
        self.show_identity_dialog(None, context).map_err(|error| error.to_string())
    }

    /// Puts `name` in the dialog's field (GITBASE-043).
    fn set_identity_name(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.identity.form.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?.set_name(name.to_owned());
        context.notify();
        Ok(())
    }

    /// Puts `email` in the dialog's field (GITBASE-043).
    fn set_identity_email(&mut self, email: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.identity.form.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?.set_email(email.to_owned());
        context.notify();
        Ok(())
    }

    /// Chooses where Git keeps the name and e-mail address (GITBASE-043).
    fn set_identity_scope(&mut self, scope: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let scope = identity_scope_from_text(scope)?;
        self.identity.form.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?.set_scope(scope);
        context.notify();
        Ok(())
    }

    /// Saves the name and e-mail address at the chosen scope and tries the commit again. That is the commit Git refused for want of an author; when no commit
    /// was refused, it is the one the Commit button would make with the message in the message box (GITBASE-043).
    fn confirm_identity(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let form = self.identity.form.as_ref().ok_or_else(|| NO_DIALOG.to_owned())?;
        let (name, email) = form.values()?;
        let scope = form.scope();
        let retry = form.retry().cloned();
        let command = retry.as_ref().map_or_else(|| self.commit_button_command(), |retry| retry.command);
        let message = retry.as_ref().map_or_else(|| committed_text(self.commit_message()), |retry| retry.message.clone());
        if message.is_empty() {
            let problem = "Type a message for the commit first.";
            self.show_information(problem, context);
            return Err(problem.to_owned());
        }
        self.check_command(OperationCommand::SetIdentity, context)?;
        self.check_command(command, context)?;
        let top_folder = self.state().usable_snapshot()?.top_folder.clone();
        let origin = CommandDispatcher::origin(context);
        let arguments = CommandArguments::default().with("name", name).with("email", email).with("scope", scope.name());
        let setting = WantedOperation {
            part: None,
            merge: None,
            command: OperationCommand::SetIdentity,
            arguments,
            folder: self.folder.clone(),
            top_folder: top_folder.clone(),
            origin,
            message: None,
            from_dialog: false,
        };
        let started = self.start_or_ask(setting, None, context)?;
        let Some(number) = started else { return Err(NOT_STARTED.to_owned()) };
        let closed_form = self.identity.form.take().ok_or_else(|| NO_DIALOG.to_owned())?;
        closed_form.close(context);
        let wanted = WantedOperation {
            part: None,
            merge: None,
            command,
            arguments: CommandArguments::default(),
            folder: self.folder.clone(),
            top_folder,
            origin,
            message: Some(message),
            from_dialog: false,
        };
        self.identity.retry = Some(IdentityRetry { identity_operation: number, wanted });
        context.notify();
        Ok(Some(number))
    }

    /// Closes the dialog for the name and e-mail address without writing anything (GITBASE-043).
    fn cancel_identity(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.identity.form.take().ok_or_else(|| NO_DIALOG.to_owned())?;
        form.close(context);
        context.notify();
        Ok(())
    }
}
