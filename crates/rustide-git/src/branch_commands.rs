//! The commands of branches, the branch dialog and the branch picker (GITBRANCH-020 to GITBRANCH-070, GITBASE-084, GITBASE-087).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandParameter, ParameterKind};
use rustide_user_interface::{
    CommandAgentNeeds, CommandDispatcher, DISCARD_UNSAVED_WORK, MaybeStartingCommandHandler, Question, QuestionService, StatePart, StatusMessage,
    refresh_main_window_overlays,
};
use serde_json::{Value, json};

use crate::{
    BranchList, BranchListing, BranchReference, GitOperation, GitService, RepositorySnapshot,
    branch_dialog_form::{BranchBaseKind, BranchDialogForm, BranchDialogKind},
    branch_dialog_view::BranchDialogView,
    branch_name::{branch_name_problem, name_rules_problem, typed_name},
    branch_picker::context_menu_items,
    branch_picker_state::{BranchPickerPlace, BranchTab},
    branch_question::{
        BRANCHES_STILL_READING, CANCEL_ANSWER, CHECKOUT_LEAVING_ANSWER, DeleteFacts, LeavingCommitsFacts, NEW_BRANCH_ANSWER, checkout_leaving_commits_question,
        register_branch_questions,
    },
    changes_commands::NEW_BRANCH as NEW_BRANCH_ID,
    git_commands::{
        CANCEL_BRANCH_DIALOG, CHECKOUT_BRANCH, CLOSE_BRANCH_PICKER, COMPARE_WITH_CURRENT_BRANCH, DELETE_BRANCH, MERGE_BRANCH, NEEDS_COMMIT, PIN_BRANCH,
        REBASE_ONTO_BRANCH, RENAME_BRANCH, RESTORE_DELETED_BRANCH, SELECT_BRANCH_DIALOG_TAB, SELECT_BRANCH_TAB, SET_BRANCH_DIALOG_BASE,
        SET_BRANCH_DIALOG_FILTER, SET_BRANCH_DIALOG_NAME, SET_BRANCH_FILTER, SHOW_BRANCH_PICKER, TOGGLE_BRANCH_DIALOG_BASE_LIST, TOGGLE_BRANCH_DIALOG_CHECKOUT,
        TOGGLE_BRANCH_DIALOG_TRACK,
    },
    git_service::{AfterLookUp, handler, set_check},
    operation_command::{
        BRANCH as BRANCH_ARGUMENTS, NEW_BRANCH as NEW_BRANCH_ARGUMENTS, OperationCommand, RENAME_BRANCH as RENAME_BRANCH_ARGUMENTS, delete_branch_agent_needs,
    },
    saving_before_operation::WantedOperation,
};

/// The label of `git.new-branch` (GITMENU-001, GITBRANCH-040).
const NEW_BRANCH_LABEL: &str = "New Branch...";

/// A local branch that was deleted and that Undo makes again at its commit until the next operation (GITBRANCH-054).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeletedBranch {
    /// The top folder of the repository it belonged to.
    pub(crate) top_folder: PathBuf,
    /// The branch's name.
    pub(crate) branch: String,
    /// The whole id of the commit it pointed at.
    pub(crate) commit: String,
}

/// What agents need for the commands that check out a branch: harmless while nothing is in the way, and Discard Unsaved Work when the repository has
/// changes that the checkout could touch (GITBASE-085, GITBASE-087).
pub(crate) const CHECKOUT_ACCESS: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Discard Unsaved Work when the repository has changes that the checkout could touch." };

/// What agents need for the command that deletes a branch: Push for one on a server, Commit for a local one (GITBASE-087).
const DELETE_ACCESS: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Push for a branch on a server, and the permission Commit for a local branch." };

/// What agents need for the commands of the branch dialog and the branch picker, which change nothing outside the dialogs.
const HARMLESS: AgentAccess = AgentAccess::Harmless;

/// The `tab` argument of the commands that choose a tab.
const TAB: &[CommandParameter] = &[CommandParameter { name: "tab", description: "The tab: locals or remotes.", kind: ParameterKind::Text, is_required: true }];

/// The `text` argument of the commands that set a filter.
const FILTER: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "The whole text of the filter box.", kind: ParameterKind::Text, is_required: true }];

/// The `place` argument of `git.show-branch-picker`, which only Rustide's own controls give: the branch box opens the picker under itself.
const PICKER_PLACE: &[CommandParameter] = &[CommandParameter {
    name: "place",
    description: "Where the picker opens: branch-box under the branch box, or status-bar above the status bar (the default).",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// The `name` argument of `git.set-branch-dialog-name`.
const DIALOG_NAME: &[CommandParameter] =
    &[CommandParameter { name: "name", description: "The text of the name box.", kind: ParameterKind::Text, is_required: true }];

/// The `branch` argument of the command that chooses the base branch in the New Branch dialog.
const BASE_BRANCH: &[CommandParameter] =
    &[CommandParameter { name: "branch", description: "The branch chosen in Based on, as the picker shows it.", kind: ParameterKind::Text, is_required: true }];

/// Registers the branch commands, their permissions, their enablement and the placeholders of later stages (GITBRANCH-070).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a command or a question is registered already.
pub(crate) fn register_branch_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    register_branch_questions(app)?;
    register_picker_commands(service, app)?;
    register_operation_commands(service, app)?;
    register_dialog_commands(service, app)?;
    register_placeholders(app)?;
    set_agent_needs(service, app);
    Ok(())
}

/// Registers the commands that open and close the picker and change its tab and filter.
fn register_picker_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let show =
        Command::new(SHOW_BRANCH_PICKER, "Show Branch Picker").with_shortcut("Ctrl+Alt+F3").with_feature_parameters(PICKER_PLACE).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, show, Some(handler(service, GitService::show_branch_picker_command)))?;
    set_check(app, SHOW_BRANCH_PICKER, service, |this, _| this.state().usable_snapshot().map(drop));
    let close = Command::new(CLOSE_BRANCH_PICKER, "Close Branch Picker").with_agent_access(HARMLESS);
    CommandDispatcher::register(app, close, Some(handler(service, |this, _, context| this.close_branch_picker_command(context))))?;
    let select = Command::new(SELECT_BRANCH_TAB, "Select Branch Tab").with_parameters(TAB).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, select, Some(handler(service, GitService::select_branch_tab_command)))?;
    let filter = Command::new(SET_BRANCH_FILTER, "Set Branch Filter").with_parameters(FILTER).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, filter, Some(handler(service, GitService::set_branch_filter_command)))?;
    Ok(())
}

/// Registers the commands that check out, create, rename and delete branches.
fn register_operation_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let checkout = Command::new(CHECKOUT_BRANCH, "Checkout Branch").with_parameters(BRANCH_ARGUMENTS).with_agent_access(CHECKOUT_ACCESS);
    register_branch_starting(service, app, checkout, GitService::checkout_branch_command)?;
    set_check(app, CHECKOUT_BRANCH, service, |this, check_app| this.check_command(OperationCommand::CheckoutBranch, check_app));

    let new_branch =
        Command::new(NEW_BRANCH_ID, NEW_BRANCH_LABEL).with_parameters(NEW_BRANCH_ARGUMENTS).with_icon("new-branch").with_agent_access(CHECKOUT_ACCESS);
    register_branch_starting(service, app, new_branch, GitService::new_branch_command)?;
    set_check(app, NEW_BRANCH_ID, service, |this, check_app| this.check_command(OperationCommand::NewBranch, check_app));

    let rename = Command::new(RENAME_BRANCH, "Rename Branch...").with_parameters(RENAME_BRANCH_ARGUMENTS).with_icon("rename").with_agent_access(HARMLESS);
    register_branch_starting(service, app, rename, GitService::rename_branch_command)?;
    set_check(app, RENAME_BRANCH, service, |this, check_app| this.check_command(OperationCommand::RenameBranch, check_app));

    let delete = Command::new(DELETE_BRANCH, "Delete Branch").with_parameters(BRANCH_ARGUMENTS).with_icon("remove").with_agent_access(DELETE_ACCESS);
    register_branch_starting(service, app, delete, GitService::delete_branch_command)?;
    set_check(app, DELETE_BRANCH, service, |this, check_app| this.check_command(OperationCommand::DeleteBranch, check_app));

    let restore = Command::new(RESTORE_DELETED_BRANCH, "Restore Deleted Branch").with_agent_access(HARMLESS);
    register_branch_starting(service, app, restore, GitService::restore_deleted_branch_command)?;
    Ok(())
}

/// The function of a branch command that starts an operation or does all its work itself.
type BranchCommandRun = fn(&mut GitService, &CommandArguments, &mut Context<'_, GitService>) -> Result<Option<u64>, String>;

/// Registers `command`, whose handler is `run` on the service, as one that may start an operation or do all its work itself (GITBRANCH-070).
fn register_branch_starting(service: &Entity<GitService>, app: &mut App, command: Command, run: BranchCommandRun) -> Result<(), CommandError> {
    let started = service.downgrade();
    let handler: MaybeStartingCommandHandler = Rc::new(move |arguments, handler_app| {
        started.update(handler_app, |this, context| run(this, arguments, context)).unwrap_or_else(|error| Err(error.to_string()))
    });
    CommandDispatcher::register_maybe_starting(app, command, handler)
}

/// Registers the commands of the branch dialogs (GITBRANCH-040 to GITBRANCH-050, GITBRANCH-070).
fn register_dialog_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let set_name = Command::new(SET_BRANCH_DIALOG_NAME, "Set Branch Name").with_parameters(DIALOG_NAME).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, set_name, Some(handler(service, GitService::set_branch_dialog_name_command)))?;
    let set_base = Command::new(SET_BRANCH_DIALOG_BASE, "Choose Base Branch").with_parameters(BASE_BRANCH).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, set_base, Some(handler(service, GitService::set_branch_dialog_base_command)))?;
    let checkout = Command::new(TOGGLE_BRANCH_DIALOG_CHECKOUT, "Toggle Checkout Branch").with_agent_access(HARMLESS);
    CommandDispatcher::register(app, checkout, Some(handler(service, |this, _, context| this.toggle_branch_dialog_checkout_command(context))))?;
    let track = Command::new(TOGGLE_BRANCH_DIALOG_TRACK, "Toggle Track Remote Branch").with_agent_access(HARMLESS);
    CommandDispatcher::register(app, track, Some(handler(service, |this, _, context| this.toggle_branch_dialog_track_command(context))))?;
    let base_list = Command::new(TOGGLE_BRANCH_DIALOG_BASE_LIST, "Open or Close Branch List").with_agent_access(HARMLESS);
    CommandDispatcher::register(app, base_list, Some(handler(service, |this, _, context| this.toggle_branch_dialog_base_list_command(context))))?;
    let dialog_tab = Command::new(SELECT_BRANCH_DIALOG_TAB, "Select Branch Dialog Tab").with_parameters(TAB).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, dialog_tab, Some(handler(service, GitService::select_branch_dialog_tab_command)))?;
    let dialog_filter = Command::new(SET_BRANCH_DIALOG_FILTER, "Set Branch Dialog Filter").with_parameters(FILTER).with_agent_access(HARMLESS);
    CommandDispatcher::register(app, dialog_filter, Some(handler(service, GitService::set_branch_dialog_filter_command)))?;
    let cancel = Command::new(CANCEL_BRANCH_DIALOG, "Cancel Branch Dialog").with_agent_access(HARMLESS);
    CommandDispatcher::register(app, cancel, Some(handler(service, |this, _, context| this.cancel_branch_dialog_command(context))))?;
    Ok(())
}

/// Registers the placeholders for the commands of later stages that the branch picker's row menu shows in the not-implemented red (GITBRANCH-011,
/// GITBASE-070).
fn register_placeholders(app: &mut App) -> Result<(), CommandError> {
    let placeholders = [
        Command::new(MERGE_BRANCH, "Merge into Current Branch").with_icon("compare").with_agent_access(NEEDS_COMMIT),
        Command::new(REBASE_ONTO_BRANCH, "Rebase Current Branch onto").with_icon("branch-following").with_agent_access(NEEDS_COMMIT),
        Command::new(COMPARE_WITH_CURRENT_BRANCH, "Compare with Current Branch...").with_icon("compare").with_agent_access(HARMLESS),
        Command::new(PIN_BRANCH, "Pin to Top").with_icon("pin").with_agent_access(HARMLESS),
    ];
    for command in placeholders {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    Ok(())
}

/// Tells the dispatcher what agents need for the commands whose need depends on the state (GITBASE-087).
fn set_agent_needs(service: &Entity<GitService>, app: &mut App) {
    let checkout = service.downgrade();
    let checkout_needs: CommandAgentNeeds = Rc::new(move |_, needs_app| {
        let Some(entity) = checkout.upgrade() else { return Ok(Vec::new()) };
        let git = entity.read(needs_app);
        Ok(if git.needs_discard_for_checkout(needs_app) { vec![&DISCARD_UNSAVED_WORK] } else { Vec::new() })
    });
    CommandDispatcher::set_agent_needs(app, CHECKOUT_BRANCH, checkout_needs);
    let new_branch = service.downgrade();
    let new_branch_needs: CommandAgentNeeds = Rc::new(move |arguments, needs_app| {
        let Some(entity) = new_branch.upgrade() else { return Ok(Vec::new()) };
        let git = entity.read(needs_app);
        Ok(if git.new_branch_needs_discard(arguments, needs_app) { vec![&DISCARD_UNSAVED_WORK] } else { Vec::new() })
    });
    CommandDispatcher::set_agent_needs(app, NEW_BRANCH_ID, new_branch_needs);
    let delete = service.downgrade();
    let delete_needs: CommandAgentNeeds = Rc::new(move |arguments, needs_app| {
        let Some(entity) = delete.upgrade() else { return Ok(vec![&crate::COMMIT]) };
        let git = entity.read(needs_app);
        Ok(delete_branch_agent_needs(git.state().snapshot(), git.branches.listing(), arguments.get("branch")))
    });
    CommandDispatcher::set_agent_needs(app, DELETE_BRANCH, delete_needs);
}

impl GitService {
    /// Returns whether the repository has changes or unsaved documents that a checkout could touch, so that an agent needs Discard Unsaved Work
    /// (GITBASE-087).
    pub(crate) fn needs_discard_for_checkout(&self, app: &App) -> bool {
        let Some(snapshot) = self.state().snapshot() else { return false };
        if !snapshot.files.is_empty() {
            return true;
        }
        self.documents.read(app).documents().iter().any(|entry| entry.is_dirty(app) && snapshot.document_path(entry.path()).is_some())
    }

    /// Returns whether `git.new-branch` with `arguments` would check out over changed files, so that an agent needs Discard Unsaved Work
    /// (GITBASE-087).
    pub(crate) fn new_branch_needs_discard(&self, arguments: &CommandArguments, app: &App) -> bool {
        if arguments.get("name").is_none_or(str::is_empty) {
            return false;
        }
        let is_checked_out = match arguments.get("checkout").map(str::trim) {
            Some("false") => false,
            Some("true") | None => true,
            Some(_) => return false,
        };
        if !is_checked_out {
            return false;
        }
        let Some(snapshot) = self.state().snapshot() else { return false };
        let Some(base) = arguments.get("based-on") else { return false };
        if snapshot.branch.as_deref() == Some(base) {
            return false;
        }
        self.needs_discard_for_checkout(app)
    }

    /// Returns the part `part` of the state `git.branches` (GITBRANCH-071).
    pub(crate) fn branches_state(&self, part: StatePart, app: &App) -> Value {
        let snapshot = self.state().snapshot();
        let mut value = self.branches.branches_json(snapshot, part);
        let context_menu_branch = self.branch_picker_view.as_ref().and_then(|view| view.read(app).context_menu_branch().cloned());
        let context_menu = context_menu_branch
            .as_deref()
            .and_then(|name| {
                let listing = self.branches.listing()?;
                let snapshot = snapshot?;
                let branch = listing.named(name)?;
                let is_current = !branch.is_remote && snapshot.branch.as_deref() == Some(branch.name.as_str());
                let is_ongoing = snapshot.ongoing_operation.is_some();
                Some(context_menu_items(branch, is_current, is_ongoing))
            })
            .unwrap_or_default();
        if let Some(fields) = value.as_object_mut() {
            fields.insert("isReading".to_owned(), json!(self.branches.is_reading));
            fields.insert("isPickerOpen".to_owned(), json!(self.picker.is_open));
            fields.insert("pickerPlace".to_owned(), json!(self.picker.place.name()));
            fields.insert("pickerTab".to_owned(), json!(self.picker.tab.name()));
            fields.insert("pickerFilter".to_owned(), json!(self.picker.filter));
            fields.insert("isContextMenuOpen".to_owned(), json!(context_menu_branch.is_some()));
            fields.insert("contextMenu".to_owned(), rustide_user_interface::menu_rows_state(&context_menu, app));
        }
        value
    }

    /// Returns the state `git.branch-dialog` (GITBRANCH-071), or null while no branch dialog is open.
    pub(crate) fn branch_dialog_state(&self) -> Value {
        let Some(form) = &self.branch_dialog else { return Value::Null };
        let Some(snapshot) = self.state().snapshot() else { return Value::Null };
        form.to_json(self.branches.listing(), snapshot)
    }

    /// Starts reading the branches, or notes that another read is wanted once the running one ends (GITBRANCH-072).
    pub(crate) fn refresh_branches(&mut self, context: &mut Context<'_, Self>) {
        self.branches.is_loaded = true;
        if self.state().snapshot().is_none() || self.folder.is_none() {
            return;
        }
        if self.branches.is_reading {
            self.branches.is_refresh_wanted = true;
            return;
        }
        self.start_branch_read(context);
    }

    /// Starts one read of the branches away from the user interface thread (GITBRANCH-072).
    fn start_branch_read(&mut self, context: &mut Context<'_, Self>) {
        let Some(top_folder) = self.state().snapshot().map(|snapshot| snapshot.top_folder.clone()) else { return };
        if self.folder.is_none() {
            return;
        }
        self.branches.is_reading = true;
        self.branches.is_refresh_wanted = false;
        let running = self.reader.start_branch_read(&top_folder);
        let read = context.background_spawn(async move {
            let listing = running.result.recv().await.ok();
            // Keeping the whole value until the result is there keeps the read alive until then.
            drop(running);
            listing
        });
        self.branch_read = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut gpui::AsyncApp| {
            let listing = read.await;
            let finished = service.update(task_context, |this, update_context| this.finish_branch_read(&top_folder, listing, update_context));
            if finished.is_err() {
                tracing::debug!("the branches were read after the Git service was gone");
            }
        }));
        context.notify();
    }

    /// Takes over the result of a branch read for the repository `top_folder` (GITBASE-015, GITBRANCH-072).
    pub(crate) fn finish_branch_read(&mut self, top_folder: &Path, listing: Option<BranchListing>, context: &mut Context<'_, Self>) {
        self.branch_read = None;
        self.branches.is_reading = false;
        let is_current = self.state().snapshot().is_some_and(|snapshot| snapshot.top_folder == top_folder);
        if is_current {
            match listing {
                Some(BranchListing::Ready(branches)) => {
                    let read_branches = *branches;
                    if let Some(form) = &mut self.branch_dialog
                        && let Some(snapshot) = self.state.snapshot()
                    {
                        form.resolve_base(&read_branches, snapshot);
                    }
                    self.branches.take_listing(read_branches);
                    self.after_branches_changed(context);
                }
                Some(BranchListing::Unreadable { message }) => {
                    tracing::warn!(?message, "the branches could not be read");
                    self.branches.problem = Some(message);
                }
                None => {}
            }
        }
        if self.branches.is_refresh_wanted && self.state().snapshot().is_some() {
            self.branches.is_refresh_wanted = false;
            self.start_branch_read(context);
        }
        context.notify();
    }

    /// Notes that the list of branches changed, so that the picker and the dialog draw it and check names again.
    pub(crate) fn after_branches_changed(&mut self, context: &mut Context<'_, Self>) {
        let listing = self.branches.listing();
        if let Some(form) = &mut self.branch_dialog {
            form.update_follows(listing);
        }
        if self.picker.is_open {
            refresh_main_window_overlays(context);
        }
    }

    /// Reads the branches again after the repository changed, when the branch list was asked for before (GITBRANCH-072).
    pub(crate) fn reload_branches_after_change(&mut self, context: &mut Context<'_, Self>) {
        if self.branches.is_loaded && self.state().snapshot().is_some() {
            self.refresh_branches(context);
        }
        if self.picker.is_open {
            refresh_main_window_overlays(context);
        }
    }

    /// Shows the branch picker at `place`, or closes it when it is open there already (GITBRANCH-001).
    fn show_branch_picker_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let place = match arguments.get("place") {
            Some(text) => BranchPickerPlace::parse(text).ok_or_else(|| format!("{text} is not branch-box or status-bar."))?,
            None => BranchPickerPlace::StatusBar,
        };
        self.state().usable_snapshot().map(drop)?;
        if self.picker.is_open && self.picker.place == place {
            self.close_picker(context);
            return Ok(());
        }
        self.picker.open(place);
        self.refresh_branches(context);
        context.notify();
        refresh_main_window_overlays(context);
        Ok(())
    }

    /// Closes the branch picker (GITBRANCH-001).
    fn close_branch_picker_command(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.picker.is_open {
            return Err("The branch picker is not open.".to_owned());
        }
        self.close_picker(context);
        Ok(())
    }

    /// Closes the picker when it is open, without failing when it is not.
    pub(crate) fn close_picker(&mut self, context: &mut Context<'_, Self>) {
        self.picker.close();
        context.notify();
        refresh_main_window_overlays(context);
    }

    /// Closes the picker when it is open, for a command that is done with it.
    fn close_picker_if_open(&mut self, context: &mut Context<'_, Self>) {
        if self.picker.is_open {
            self.close_picker(context);
        }
    }

    /// Chooses the tab of the branch picker (GITBRANCH-003, GITBRANCH-008).
    fn select_branch_tab_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.picker.is_open {
            return Err("The branch picker is not open.".to_owned());
        }
        let tab = tab_argument(arguments)?;
        self.picker.tab = tab;
        context.notify();
        refresh_main_window_overlays(context);
        Ok(())
    }

    /// Puts `text` in the filter box of the branch picker (GITBRANCH-008).
    fn set_branch_filter_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("text").ok_or_else(|| "The text of the filter is missing.".to_owned())?;
        let mut handled = false;
        if self.picker.is_open {
            handled = true;
            if self.picker.filter != text {
                text.clone_into(&mut self.picker.filter);
                context.notify();
                refresh_main_window_overlays(context);
            }
        }
        if let Some(window) = self.git_repository_window.as_ref().and_then(WeakEntity::upgrade) {
            handled = true;
            let text = text.to_owned();
            context.defer(move |app| {
                window.update(app, |window, window_context| window.apply_branch_filter(&text, window_context));
            });
        }
        if !handled {
            return Err("The branch picker is not open.".to_owned());
        }
        Ok(())
    }

    /// Checks out the branch that `arguments` names, or opens the New Branch dialog for a remote branch whose name a local branch has already without
    /// following it (GITBRANCH-020, GITBRANCH-023).
    pub(crate) fn checkout_branch_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let Some(name) = arguments.get("branch").filter(|value| !value.is_empty()) else { return Err("The branch is missing.".to_owned()) };
        check_branch_argument(name)?;
        self.check_command(OperationCommand::CheckoutBranch, context)?;
        let mut is_missing = false;
        let target = {
            let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
            if let Some(listing) = self.branches.listing() {
                Some(checkout_target(snapshot, listing, name)?)
            } else {
                is_missing = true;
                None
            }
        };
        let Some(target) = target else {
            if is_missing {
                self.refresh_branches(context);
            }
            return Err(BRANCHES_STILL_READING.to_owned());
        };
        match target {
            CheckoutTarget::Local(branch) => {
                self.close_picker_if_open(context);
                let wanted = self.wanted_operation(OperationCommand::CheckoutBranch, CommandArguments::default().with("branch", branch), context, false)?;
                self.start_or_ask(wanted, None, context)
            }
            CheckoutTarget::Remote { remote_branch, local_branch } => {
                self.close_picker_if_open(context);
                let remote_arguments = CommandArguments::default().with("branch", remote_branch).with("local", local_branch);
                let wanted = self.wanted_operation(OperationCommand::CheckoutRemoteBranch, remote_arguments, context, false)?;
                self.start_or_ask(wanted, None, context)
            }
            CheckoutTarget::NewBranchDialog(remote) => {
                self.close_picker_if_open(context);
                self.show_new_branch_dialog(Some(remote), context)?;
                Ok(None)
            }
        }
    }

    /// Creates a branch with `arguments`, or opens the dialog when `name` is left out (GITBRANCH-040 to GITBRANCH-042).
    pub(crate) fn new_branch_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_command(OperationCommand::NewBranch, context)?;
        let Some(name_argument) = arguments.get("name") else {
            self.close_picker_if_open(context);
            let base = self.dialog_base(arguments);
            self.show_new_branch_dialog(base, context)?;
            return Ok(None);
        };
        let from_dialog = matches!(&self.branch_dialog, Some(dialog) if matches!(dialog.kind, BranchDialogKind::New));
        match self.new_branch_wanted(arguments, name_argument, context, from_dialog) {
            Ok(wanted) => {
                self.close_picker_if_open(context);
                self.start_or_ask(wanted, None, context)
            }
            Err(problem) => {
                if from_dialog {
                    self.set_dialog_failure(&problem, context);
                }
                Err(problem)
            }
        }
    }

    /// Returns the base that `git.new-branch` names for the dialog it opens, or `None` when it opens on the current branch (GITBRANCH-040, GITHISTORY-013,
    /// GITHISTORY-014, GITHISTORY-060).
    fn dialog_base(&self, arguments: &CommandArguments) -> Option<BranchReference> {
        let base_name = arguments.get("based-on").map(str::trim).filter(|value| !value.is_empty())?;
        let snapshot = self.state.snapshot()?;
        Some(match self.branches.listing() {
            Some(listing) => resolve_dialog_base(base_name, listing, snapshot),
            None if snapshot.branch.as_deref() == Some(base_name) => BranchReference::Local(base_name.to_owned()),
            None if is_commit_reference(base_name, snapshot.commit.as_deref()) => BranchReference::Revision(base_name.to_owned()),
            // Whether it is a local or a remote branch, or another revision, is resolved when the branches arrive.
            None => BranchReference::Local(base_name.to_owned()),
        })
    }

    /// Returns the operation that creates a branch from the arguments of `git.new-branch`, or why they cannot be used (GITBRANCH-041).
    #[expect(clippy::too_many_lines, reason = "the checks and choices for a new branch follow the order in which the dialog shows them")]
    fn new_branch_wanted(
        &mut self,
        arguments: &CommandArguments,
        name: &str,
        context: &mut Context<'_, Self>,
        from_dialog: bool,
    ) -> Result<WantedOperation, String> {
        let name = name.trim().to_owned();
        if let Some(problem) = name_rules_problem(&name) {
            return Err(problem.to_owned());
        }
        let mut needs_read = false;
        let resolution = {
            let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
            let listing = self.branches.listing();
            (|| {
                let mut locals: Vec<&str> = listing
                    .map_or_else(Vec::new, |listing| listing.branches.iter().filter(|branch| !branch.is_remote).map(|branch| branch.name.as_str()).collect());
                if let Some(current) = snapshot.branch.as_deref()
                    && !locals.contains(&current)
                {
                    locals.push(current);
                }
                if let Some(problem) = branch_name_problem(&name, &locals, None) {
                    return Err(problem);
                }
                let base_name = arguments
                    .get("based-on")
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .or_else(|| snapshot.branch.clone())
                    .ok_or_else(|| "Choose the branch to start at.".to_owned())?;
                let base = listing
                    .and_then(|listing| {
                        listing
                            .local_named(&base_name)
                            .map(|branch| BranchReference::Local(branch.name.clone()))
                            .or_else(|| listing.remote_named(&base_name).map(|branch| BranchReference::Remote(branch.name.clone())))
                    })
                    .or_else(|| (snapshot.branch.as_deref() == Some(base_name.as_str())).then(|| BranchReference::Local(base_name.clone())))
                    .or_else(|| is_commit_reference(&base_name, snapshot.commit.as_deref()).then(|| BranchReference::Revision(base_name.clone())))
                    .or_else(|| listing.map(|_| BranchReference::Revision(base_name.clone())));
                match base {
                    Some(base) if matches!(&base, BranchReference::Revision(revision) if revision.starts_with('-')) => {
                        Err("A commit or tag name cannot start with a dash.".to_owned())
                    }
                    Some(base) => Ok(base),
                    None => {
                        needs_read = true;
                        Err(BRANCHES_STILL_READING.to_owned())
                    }
                }
            })()
        };
        let base = match resolution {
            Ok(base) => base,
            Err(problem) => {
                if needs_read {
                    self.refresh_branches(context);
                }
                return Err(problem);
            }
        };
        let is_checked_out = match arguments.get("checkout").map(str::trim) {
            None => true,
            Some(text) => parse_bool(text)?,
        };
        let tracks_remote = match arguments.get("track").map(str::trim) {
            Some(text) => {
                let tracked = parse_bool(text)?;
                if tracked && !base.is_remote() {
                    return Err("Only a branch on a server can be tracked.".to_owned());
                }
                tracked
            }
            None => base.is_remote() && remote_short_name(base.name()) == name,
        };
        let internal = CommandArguments::default()
            .with("name", name)
            .with("base", base.name().to_owned())
            .with("base-kind", base.kind_name())
            .with("checkout", is_checked_out.to_string())
            .with("track", tracks_remote.to_string());
        self.wanted_operation(OperationCommand::NewBranch, internal, context, from_dialog)
    }

    /// Opens the Rename dialog for `arguments["branch"]`, or renames it when `name` is there too (GITBRANCH-050).
    pub(crate) fn rename_branch_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let Some(branch) = arguments.get("branch").filter(|value| !value.is_empty()) else { return Err("The branch is missing.".to_owned()) };
        check_branch_argument(branch)?;
        self.check_command(OperationCommand::RenameBranch, context)?;
        let Some(new_name) = arguments.get("name") else {
            let needs_read = {
                let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
                match self.branches.listing() {
                    Some(listing) => {
                        rename_target_problem(listing, branch)?;
                        false
                    }
                    None if snapshot.branch.as_deref() == Some(branch) => false,
                    None => true,
                }
            };
            if needs_read {
                return Err(self.start_rename_read(context));
            }
            self.close_picker_if_open(context);
            self.show_rename_branch_dialog(branch, context)?;
            return Ok(None);
        };
        let from_dialog =
            matches!(&self.branch_dialog, Some(dialog) if matches!(&dialog.kind, BranchDialogKind::Rename { branch: renamed, .. } if renamed == branch));
        let result = self.rename_wanted(branch, new_name, context, from_dialog);
        match result {
            Ok(wanted) => {
                self.close_picker_if_open(context);
                self.start_or_ask(wanted, None, context)
            }
            Err(problem) => {
                if from_dialog {
                    self.set_dialog_failure(&problem, context);
                }
                Err(problem)
            }
        }
    }

    /// Starts reading the branches when a rename needs them and returns what the command says meanwhile (GITBRANCH-050).
    fn start_rename_read(&mut self, context: &mut Context<'_, Self>) -> String {
        self.refresh_branches(context);
        BRANCHES_STILL_READING.to_owned()
    }

    /// Returns the operation that renames `branch` to `new_name`, or why the name cannot be used (GITBRANCH-041, GITBRANCH-050).
    fn rename_wanted(&mut self, branch: &str, new_name: &str, context: &mut Context<'_, Self>, from_dialog: bool) -> Result<WantedOperation, String> {
        let new_name = new_name.trim().to_owned();
        if let Some(problem) = name_rules_problem(&new_name) {
            return Err(problem.to_owned());
        }
        let mut needs_read = false;
        let check = {
            let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
            let listing = self.branches.listing();
            (|| {
                match listing {
                    Some(listing) => rename_target_problem(listing, branch)?,
                    None if snapshot.branch.as_deref() == Some(branch) => {}
                    None => {
                        needs_read = true;
                        return Err(BRANCHES_STILL_READING.to_owned());
                    }
                }
                let mut locals: Vec<&str> = listing
                    .map_or_else(Vec::new, |listing| listing.branches.iter().filter(|listed| !listed.is_remote).map(|listed| listed.name.as_str()).collect());
                if let Some(current) = snapshot.branch.as_deref()
                    && !locals.contains(&current)
                {
                    locals.push(current);
                }
                branch_name_problem(&new_name, &locals, Some(branch)).map_or(Ok(()), Err)
            })()
        };
        if let Err(problem) = check {
            if needs_read {
                self.refresh_branches(context);
            }
            return Err(problem);
        }
        let arguments = CommandArguments::default().with("branch", branch.to_owned()).with("name", new_name);
        self.wanted_operation(OperationCommand::RenameBranch, arguments, context, from_dialog)
    }

    /// Deletes the local branch that `arguments` names, after asking (GITBRANCH-052, GITBASE-060, GITBASE-063).
    pub(crate) fn delete_branch_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let Some(branch) = arguments.get("branch").filter(|value| !value.is_empty()) else { return Err("The branch is missing.".to_owned()) };
        check_branch_argument(branch)?;
        let is_remote = {
            let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
            match self.branches.listing() {
                Some(listing) => {
                    if listing.local_named(branch).is_some() {
                        false
                    } else if listing.remote_named(branch).is_some() {
                        true
                    } else {
                        return Err(format!("There is no branch named {branch}."));
                    }
                }
                None => {
                    if snapshot.local_branch_names.iter().any(|name| name == branch) || snapshot.branch.as_deref() == Some(branch) {
                        false
                    } else if snapshot.remote_branch_names.iter().any(|name| name == branch) {
                        true
                    } else {
                        return Err(format!("There is no branch named {branch}."));
                    }
                }
            }
        };
        if is_remote {
            self.check_command(OperationCommand::DeleteRemoteBranch, context)?;
            let remote_arguments = CommandArguments::default().with("branch", branch);
            let wanted = self.wanted_operation(OperationCommand::DeleteRemoteBranch, remote_arguments, context, false)?;
            return self.start_or_ask(wanted, None, context);
        }
        self.check_command(OperationCommand::DeleteBranch, context)?;
        let mut needs_read = false;
        let facts = {
            let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
            match DeleteFacts::of(snapshot, self.branches.listing(), branch) {
                Ok(facts) => Ok(facts),
                Err(problem) => {
                    needs_read = self.branches.listing().is_none();
                    Err(problem)
                }
            }
        };
        let facts = match facts {
            Ok(facts) => facts,
            Err(problem) => {
                if needs_read {
                    self.refresh_branches(context);
                }
                return Err(problem);
            }
        };
        let delete_arguments = CommandArguments::default().with("branch", facts.branch).with("commit", facts.commit);
        let wanted = self.wanted_operation(OperationCommand::DeleteBranch, delete_arguments, context, false)?;
        self.start_or_ask(wanted, None, context)
    }

    /// Makes the deleted branch again at its commit, while the message bar offers Undo (GITBRANCH-054).
    pub(crate) fn restore_deleted_branch_command(&mut self, _arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let Some(deleted) = self.pending_deleted_branch.clone() else { return Err("No deleted branch can be restored.".to_owned()) };
        let Some(snapshot) = self.state().snapshot() else { return Err("No solution is open.".to_owned()) };
        if deleted.top_folder != snapshot.top_folder {
            return Err("No deleted branch can be restored.".to_owned());
        }
        self.check_command(OperationCommand::RestoreBranch, context)?;
        let arguments = CommandArguments::default().with("branch", deleted.branch).with("commit", deleted.commit);
        let wanted = self.wanted_operation(OperationCommand::RestoreBranch, arguments, context, false)?;
        self.start_or_ask(wanted, None, context)
    }

    /// Returns the operation that `arguments` asks for, with the solution and repository that are open now (GITBRANCH-020, GITBRANCH-040, GITBRANCH-050).
    fn wanted_operation(
        &self,
        command: OperationCommand,
        arguments: CommandArguments,
        context: &Context<'_, Self>,
        from_dialog: bool,
    ) -> Result<WantedOperation, String> {
        let top_folder = self.state().usable_snapshot()?.top_folder.clone();
        Ok(WantedOperation {
            command,
            arguments,
            folder: self.folder.clone(),
            top_folder,
            origin: CommandDispatcher::origin(context),
            message: None,
            from_dialog,
        })
    }

    /// Puts `text` in the name box of the open branch dialog, turning spaces into hyphens while typing (GITBRANCH-041).
    fn set_branch_dialog_name_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("name").ok_or_else(|| "The name is missing.".to_owned())?;
        let typed = typed_name(text);
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if form.name != typed {
            form.name = typed;
            form.failure = None;
            context.notify();
        }
        Ok(())
    }

    /// Chooses the branch in "Based on:" of the New Branch dialog (GITBRANCH-040).
    fn set_branch_dialog_base_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let branch = arguments.get("branch").ok_or_else(|| "The branch is missing.".to_owned())?;
        let is_new = matches!(&self.branch_dialog, Some(form) if matches!(form.kind, BranchDialogKind::New));
        if !is_new {
            return Err(if self.branch_dialog.is_some() {
                "The open branch dialog has no base branch to choose.".to_owned()
            } else {
                "The branch dialog is not open.".to_owned()
            });
        }
        let chosen = {
            let Some(listing) = self.branches.listing() else {
                return Err(self.start_dialog_read(context));
            };
            listing
                .local_named(branch)
                .map(|found| (found.name.clone(), false))
                .or_else(|| listing.remote_named(branch).map(|found| (found.name.clone(), true)))
                .ok_or_else(|| format!("There is no branch named {branch}."))?
        };
        let Some(form) = self.branch_dialog.as_mut() else { return Err("The branch dialog is not open.".to_owned()) };
        form.base = chosen.0;
        form.is_base_remote = chosen.1;
        form.base_kind = BranchBaseKind::Branch;
        form.track_override = None;
        form.base_list.is_open = false;
        form.failure = None;
        context.notify();
        Ok(())
    }

    /// Ticks or unticks "Checkout branch" in the New Branch dialog (GITBRANCH-040).
    fn toggle_branch_dialog_checkout_command(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if !matches!(form.kind, BranchDialogKind::New) {
            return Err("The open branch dialog has no checkout choice.".to_owned());
        }
        form.is_checkout_checked = !form.is_checkout_checked;
        context.notify();
        Ok(())
    }

    /// Ticks or unticks "Track remote branch" in the New Branch dialog (GITBRANCH-040).
    fn toggle_branch_dialog_track_command(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if !form.is_track_visible() {
            return Err("Only a branch on a server can be tracked.".to_owned());
        }
        let current = form.is_track_checked();
        form.track_override = Some(!current);
        context.notify();
        Ok(())
    }

    /// Opens or closes the "Based on:" list of the New Branch dialog (GITBRANCH-040).
    fn toggle_branch_dialog_base_list_command(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if !matches!(form.kind, BranchDialogKind::New) {
            return Err("The open branch dialog has no list of base branches.".to_owned());
        }
        if form.base_list.is_open {
            form.base_list.is_open = false;
        } else {
            form.base_list.is_open = true;
            form.base_list.tab = BranchTab::Locals;
            form.base_list.filter.clear();
        }
        context.notify();
        Ok(())
    }

    /// Chooses the tab of the "Based on:" list of the New Branch dialog (GITBRANCH-040).
    fn select_branch_dialog_tab_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let tab = tab_argument(arguments)?;
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if !matches!(form.kind, BranchDialogKind::New) {
            return Err("The open branch dialog has no list of base branches.".to_owned());
        }
        form.base_list.tab = tab;
        context.notify();
        Ok(())
    }

    /// Puts `text` in the filter box of the "Based on:" list of the New Branch dialog (GITBRANCH-040).
    fn set_branch_dialog_filter_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = arguments.get("text").ok_or_else(|| "The text of the filter is missing.".to_owned())?;
        let form = self.branch_dialog.as_mut().ok_or_else(|| "The branch dialog is not open.".to_owned())?;
        if !matches!(form.kind, BranchDialogKind::New) {
            return Err("The open branch dialog has no list of base branches.".to_owned());
        }
        text.clone_into(&mut form.base_list.filter);
        context.notify();
        Ok(())
    }

    /// Closes the open branch dialog without doing anything (GITBRANCH-040, GITBRANCH-050).
    fn cancel_branch_dialog_command(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(form) = self.branch_dialog.take() else { return Err("The branch dialog is not open.".to_owned()) };
        form.close(context);
        context.notify();
        Ok(())
    }

    /// Records `problem` as the line that the open branch dialog shows below its name box (GITBRANCH-042).
    pub(crate) fn set_dialog_failure(&mut self, problem: &str, context: &mut Context<'_, Self>) {
        if let Some(form) = &mut self.branch_dialog {
            form.failure = Some(problem.to_owned());
            context.notify();
        }
    }

    /// Opens the dialog to create a branch, based on `base` or else the current branch (GITBRANCH-040).
    pub(crate) fn show_new_branch_dialog(&mut self, base: Option<BranchReference>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(dialog) = &self.branch_dialog {
            match &dialog.kind {
                BranchDialogKind::New => {
                    if let Some(window) = dialog.window {
                        window.bring_to_front(context);
                    }
                    return Ok(());
                }
                BranchDialogKind::Rename { .. } => return Err("Another branch dialog is open.".to_owned()),
            }
        }
        self.check_command(OperationCommand::NewBranch, context)?;
        let snapshot = self.state().usable_snapshot()?.clone();
        let window = BranchDialogView::open(&context.entity(), true, context).map_err(|error| error.to_string())?;
        self.ensure_branches_for_dialog(context);
        let mut form = BranchDialogForm::new_branch(self.branches.listing(), &snapshot, base);
        form.window = window;
        self.branch_dialog = Some(form);
        context.notify();
        Ok(())
    }

    /// Opens the dialog to rename the local branch `branch` (GITBRANCH-050).
    pub(crate) fn show_rename_branch_dialog(&mut self, branch: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(dialog) = &self.branch_dialog {
            match &dialog.kind {
                BranchDialogKind::Rename { branch: open, .. } if open == branch => {
                    if let Some(window) = dialog.window {
                        window.bring_to_front(context);
                    }
                    return Ok(());
                }
                BranchDialogKind::Rename { .. } | BranchDialogKind::New => return Err("Another branch dialog is open.".to_owned()),
            }
        }
        self.check_command(OperationCommand::RenameBranch, context)?;
        self.state().usable_snapshot()?;
        let window = BranchDialogView::open(&context.entity(), false, context).map_err(|error| error.to_string())?;
        self.ensure_branches_for_dialog(context);
        let mut form = BranchDialogForm::rename(self.branches.listing(), branch);
        form.window = window;
        self.branch_dialog = Some(form);
        context.notify();
        Ok(())
    }

    /// Reads the branches anew for a dialog that is about to open (GITBRANCH-040).
    fn ensure_branches_for_dialog(&mut self, context: &mut Context<'_, Self>) {
        self.refresh_branches(context);
    }

    /// Returns what `set_branch_dialog_base_command` says while the branches have not been read (GITBRANCH-040).
    fn start_dialog_read(&mut self, context: &mut Context<'_, Self>) -> String {
        self.refresh_branches(context);
        BRANCHES_STILL_READING.to_owned()
    }

    /// Closes the branch dialog and its window, as when another solution is opened (GITBASE-015).
    pub(crate) fn close_branch_dialog(&mut self, context: &mut Context<'_, Self>) {
        if let Some(form) = self.branch_dialog.take() {
            form.close(context);
            context.notify();
        }
    }

    /// Closes the branch dialog after its operation succeeded, or keeps it and shows why the operation failed (GITBRANCH-042).
    pub(crate) fn finish_branch_dialog_operation(&mut self, succeeded: bool, failure: Option<&str>, context: &mut Context<'_, Self>) {
        if succeeded {
            if let Some(form) = self.branch_dialog.take() {
                form.close(context);
            }
            context.notify();
            return;
        }
        if let Some(form) = &mut self.branch_dialog
            && let Some(failure) = failure
        {
            form.failure = Some(failure.to_owned());
            context.notify();
        }
    }

    /// Returns what the question before checking out a branch of GITBRANCH-033 names for `operation` now, or `None` when it asks nothing.
    pub(crate) fn leaving_commits_facts(&self, operation: &GitOperation) -> Option<LeavingCommitsFacts> {
        let snapshot = self.state.snapshot()?;
        if snapshot.branch.is_some() {
            return None;
        }
        let commit = snapshot.commit.clone()?;
        let target = if let GitOperation::CheckoutBranch { branch } = operation {
            branch.clone()
        } else if let GitOperation::CheckoutRemoteBranch { remote_branch, .. } = operation {
            remote_branch.clone()
        } else if let GitOperation::CreateBranch { is_checked_out: true, base, name, .. } = operation {
            if matches!(base, BranchReference::Revision(revision) if is_commit_reference(revision, Some(commit.as_str()))) {
                return None;
            }
            name.clone()
        } else {
            return None;
        };
        let count = self.commits_on_no_branch(snapshot);
        (count > 0).then(|| LeavingCommitsFacts { top_folder: snapshot.top_folder.clone(), commit, target, count })
    }

    /// Returns how many commits the checked-out commit `snapshot` has on no branch and no branch of the server, as last counted (GITBRANCH-033).
    fn commits_on_no_branch(&self, snapshot: &RepositorySnapshot) -> u64 {
        self.no_branch_count
            .as_ref()
            .filter(|counted| counted.top_folder == snapshot.top_folder && snapshot.commit.as_deref() == Some(counted.commit.as_str()))
            .map_or(0, |counted| counted.count)
    }

    /// Asks the question of GITBRANCH-033 before `wanted` leaves commits on no branch for a branch.
    pub(crate) fn ask_leaving_commits(
        &mut self,
        wanted: WantedOperation,
        facts: LeavingCommitsFacts,
        saves_documents: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let question = checkout_leaving_commits_question(&facts, wanted.origin);
        self.ask_leaving_commits_question(wanted, facts, saves_documents, question, context)
    }

    /// Asks `question` about the commits on no branch that `facts` names (GITBRANCH-033).
    fn ask_leaving_commits_question(
        &mut self,
        wanted: WantedOperation,
        asked: LeavingCommitsFacts,
        saves_documents: bool,
        question: Question,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let service = context.weak_entity();
        let check = Self::answer_check(&wanted, move |answer| saves_documents && answer == CHECKOUT_LEAVING_ANSWER, context);
        let answered = move |answer: &'static str, answer_app: &mut App| {
            if service.update(answer_app, |this, update_context| this.follow_leaving_commits(wanted, asked, saves_documents, answer, update_context)).is_err() {
                tracing::debug!("a question was answered after the Git service was gone");
            }
        };
        self.question = Some(QuestionService::ask_with_check(context, question, check, answered).map_err(|error| error.to_string())?);
        Ok(())
    }

    /// Carries out `answer` to the question before checking out a branch over commits on no branch (GITBRANCH-033, GITBASE-063).
    fn follow_leaving_commits(
        &mut self,
        wanted: WantedOperation,
        asked: LeavingCommitsFacts,
        saves_documents: bool,
        answer: &str,
        context: &mut Context<'_, Self>,
    ) {
        self.question = None;
        if answer == CANCEL_ANSWER {
            return;
        }
        let is_same_repository = self.state.usable_snapshot().is_ok_and(|snapshot| wanted.is_for(self.folder.as_deref(), &snapshot.top_folder));
        if !is_same_repository {
            StatusMessage::set(context, "Nothing was done, because another solution or repository was opened meanwhile.");
            return;
        }
        if answer == CHECKOUT_LEAVING_ANSWER {
            self.follow_answered(wanted, AfterLookUp::LeaveCommits { asked, saves_documents }, context);
        } else if answer == NEW_BRANCH_ANSWER {
            match self.requested_now(&wanted, context) {
                Ok(requested) => {
                    let current = self.leaving_commits_facts(&requested.operation);
                    self.continue_with_new_branch(wanted, &asked, current, saves_documents, context);
                }
                Err(problem) => StatusMessage::set(context, problem),
            }
        }
    }

    /// Checks out the branch of `wanted`, under `number` if the operation has one, after the question that named `asked` was answered so. What it named is
    /// checked again, and when that has changed nothing happens and the question comes again (GITBASE-063). Returns what [`Self::start_or_ask`] does.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be checked out now.
    pub(crate) fn carry_out_leaving_commits(
        &mut self,
        number: Option<u64>,
        wanted: WantedOperation,
        asked: &LeavingCommitsFacts,
        saves_documents: bool,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let mut requested = self.requested_now(&wanted, context)?;
        if !saves_documents {
            requested.documents.clear();
        }
        match self.leaving_commits_facts(&requested.operation) {
            Some(current) if current != *asked => self.ask_leaving_commits(wanted, current, saves_documents, context).map(|()| None),
            Some(_) | None => Ok(Some(self.start_requested(number, requested, context))),
        }
    }

    /// Opens the New Branch dialog for the commits on no branch when "New Branch..." is answered (GITBRANCH-033, GITBASE-063).
    fn continue_with_new_branch(
        &mut self,
        wanted: WantedOperation,
        asked: &LeavingCommitsFacts,
        current: Option<LeavingCommitsFacts>,
        saves_documents: bool,
        context: &mut Context<'_, Self>,
    ) {
        if let Some(current) = current
            && current != *asked
        {
            if let Err(problem) = self.ask_leaving_commits(wanted, current, saves_documents, context) {
                StatusMessage::set(context, problem);
            }
            return;
        }
        let base =
            self.state.snapshot().and_then(|snapshot| if snapshot.branch.is_none() { snapshot.commit.clone().map(BranchReference::Revision) } else { None });
        if let Err(problem) = self.show_new_branch_dialog(base, context) {
            StatusMessage::set(context, problem);
        }
    }
}

/// What checking out a branch as the picker shows it leads to (GITBRANCH-020, GITBRANCH-023).
enum CheckoutTarget {
    /// An existing local branch.
    Local(String),
    /// A remote branch without a local one of its name: a local branch that follows it is made.
    Remote {
        /// The remote branch, as the picker shows it.
        remote_branch: String,
        /// The local branch's name.
        local_branch: String,
    },
    /// A remote branch whose local name another branch has without following it: the New Branch dialog opens.
    NewBranchDialog(BranchReference),
}

/// Returns what checking out `name` leads to in `snapshot`, with the branches `listing` (GITBRANCH-023).
fn checkout_target(snapshot: &RepositorySnapshot, listing: &BranchList, name: &str) -> Result<CheckoutTarget, String> {
    if let Some(local) = listing.local_named(name) {
        return Ok(CheckoutTarget::Local(local.name.clone()));
    }
    let Some(remote) = listing.remote_named(name) else {
        if snapshot.branch.as_deref() == Some(name) {
            return Ok(CheckoutTarget::Local(name.to_owned()));
        }
        return Err(format!("There is no branch named {name}."));
    };
    let remote_branch = remote.name.clone();
    let local_name = remote.local_name_of_remote().map_or_else(|| remote_branch.clone(), str::to_owned);
    match listing.local_named(&local_name) {
        None => Ok(CheckoutTarget::Remote { remote_branch, local_branch: local_name }),
        Some(local) if local.follows.as_deref() == Some(remote_branch.as_str()) => Ok(CheckoutTarget::Local(local.name.clone())),
        Some(_) => Ok(CheckoutTarget::NewBranchDialog(BranchReference::Remote(remote_branch))),
    }
}

/// Returns why `branch` cannot be renamed in `listing`, when it cannot: it is not a local branch (GITBRANCH-050).
fn rename_target_problem(listing: &BranchList, branch: &str) -> Result<(), String> {
    if listing.local_named(branch).is_some() {
        return Ok(());
    }
    if listing.remote_named(branch).is_some() {
        return Err("Only a local branch can be renamed.".to_owned());
    }
    Err(format!("There is no branch named {branch}."))
}

/// Returns the part of a remote branch's name after the remote's name: `main` for `origin/main`, and `feature/x` for `origin/feature/x`.
pub(crate) fn remote_short_name(remote_branch: &str) -> &str {
    remote_branch.split_once('/').map_or(remote_branch, |(_, rest)| rest)
}

/// Returns the base that `base_name` names in `snapshot`, with the branches `listing`: a local branch, one on a server, or another revision (GITHISTORY-013,
/// GITHISTORY-014, GITHISTORY-060).
fn resolve_dialog_base(base_name: &str, listing: &BranchList, snapshot: &RepositorySnapshot) -> BranchReference {
    if let Some(branch) = listing.local_named(base_name) {
        return BranchReference::Local(branch.name.clone());
    }
    if let Some(branch) = listing.remote_named(base_name) {
        return BranchReference::Remote(branch.name.clone());
    }
    if snapshot.branch.as_deref() == Some(base_name) {
        return BranchReference::Local(base_name.to_owned());
    }
    BranchReference::Revision(base_name.to_owned())
}

/// Returns whether `base_name` names the commit `commit`, in whole or as a short id of at least four characters.
fn is_commit_reference(base_name: &str, commit: Option<&str>) -> bool {
    commit.is_some_and(|commit| commit == base_name || (base_name.len() >= 4 && commit.starts_with(base_name)))
}

/// Returns the tab that `arguments["tab"]` names.
fn tab_argument(arguments: &CommandArguments) -> Result<BranchTab, String> {
    let name = arguments.get("tab").ok_or_else(|| "The tab is missing.".to_owned())?;
    BranchTab::parse(name).ok_or_else(|| format!("There is no tab {name}. Use locals or remotes."))
}

/// Returns why `branch` cannot be a branch name a command takes, when it cannot (GITBRANCH-061, GITBRANCH-070).
fn check_branch_argument(branch: &str) -> Result<(), String> {
    name_rules_problem(branch).map_or(Ok(()), |problem| Err(problem.to_owned()))
}

/// Returns the boolean that `text` names: `true` or `false`.
fn parse_bool(text: &str) -> Result<bool, String> {
    if text.eq_ignore_ascii_case("true") {
        Ok(true)
    } else if text.eq_ignore_ascii_case("false") {
        Ok(false)
    } else {
        Err(format!("{text} is not true or false."))
    }
}
