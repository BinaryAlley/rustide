//! What is checked of an operation for which an AI agent is responsible, once more when its turn has come (GITBASE-101, GITBASE-102, MCPOPTIONS-041).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, WeakEntity};
use rustide_commands::{AgentPermission, CommandArguments, CommandOrigin};
use rustide_user_interface::{
    AgentPermissions, CHANGE_CLOSED_FILES, CommandDispatcher, DISCARD_UNSAVED_WORK, FileAccess, PUSH, RUN_PROGRAMS, agent_refusal, permission_refusal,
};

use crate::{
    BranchReference, COMMIT, GitService, OperationRunner,
    git_service::STALE_OPERATION_PROBLEM,
    named_places::{refusal_by_name, refusal_on_disk},
    operation_command::OperationCommand,
    repository_hooks::hooks_kept_from_agent,
    repository_state::RepositoryState,
};

/// What an operation keeps of the command that wanted it while an agent is responsible for it, so that all can be checked again when its turn comes.
#[derive(Debug, Clone)]
pub(crate) struct AgentClaim {
    /// The agent.
    pub(crate) origin: CommandOrigin,
    /// The command.
    pub(crate) command: OperationCommand,
    /// What it was run with.
    pub(crate) arguments: CommandArguments,
    /// The folder of the solution that was open.
    pub(crate) folder: Option<PathBuf>,
    /// The places that the operation names and the files that it changes, as they were checked by their names ([`crate::named_places::NamedPlaces`]).
    pub(crate) places: BTreeSet<PathBuf>,
}

/// What has to be found out in the background before something of an agent goes on.
#[derive(Debug)]
pub(crate) struct AgentLookUp {
    /// Which files the agent may use.
    pub(crate) access: FileAccess,
    /// The places that are named.
    pub(crate) places: BTreeSet<PathBuf>,
    /// The repository as it is now.
    pub(crate) state: Arc<RepositoryState>,
    /// Whose hooks are looked up too, with the top folder of the repository, unless the agent may run programs or they are looked up later.
    pub(crate) hooks_of: Option<(Arc<dyn OperationRunner>, PathBuf)>,
}

impl AgentLookUp {
    /// Finds out whether the agent may use what is at the places, and that no hook is there and the agent can add none. Returns what runs the operation with
    /// the folder of the hooks that was found, or `None` when none was looked up. This reads the disk and can run Git, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the agent may not go on, as the sentence that it gets.
    pub(crate) fn finish(&self) -> Result<Option<Arc<dyn OperationRunner>>, String> {
        if let Some(snapshot) = self.state.snapshot() {
            refusal_by_name(&self.access, &self.places, snapshot).map_or(Ok(()), Err)?;
        }
        refusal_on_disk(&self.access, &self.places).map_or(Ok(()), Err)?;
        let Some((runner, top_folder)) = &self.hooks_of else { return Ok(None) };
        let folder = hooks_kept_from_agent(runner.as_ref(), top_folder, &self.access).ok_or_else(|| permission_refusal(&RUN_PROGRAMS))?;
        Ok(Some(runner.with_hooks_from(&folder)))
    }
}

impl GitService {
    /// Finds out in the background, for the operation of `claim` whose turn has come in the repository with the top folder `top_folder`, what
    /// [`AgentLookUp::finish`] says.
    ///
    /// # Errors
    ///
    /// Returns why the operation may not start, as the sentence that the agent gets.
    pub(crate) async fn look_up_turn(
        service: &WeakEntity<Self>,
        claim: &AgentClaim,
        top_folder: &Path,
        context: &mut AsyncApp,
    ) -> Result<Option<Arc<dyn OperationRunner>>, String> {
        // The user, or another Rustide, can have switched something off in the settings file (MCPOPTIONS-044).
        context.update(AgentPermissions::follow_settings_file).await;
        // Before the hooks, which would only tell of a permission that is off with it (MCPOPTIONS-043).
        context.update(|app| AgentPermissions::check_waiting(app, &[]))?;
        let look_up = service
            .update(context, |this, update_context| AgentLookUp {
                access: FileAccess::of(update_context, claim.origin),
                places: claim.places.clone(),
                state: Arc::clone(&this.state),
                hooks_of: this.hooks_to_look_up(top_folder, update_context),
            })
            .map_err(|error| error.to_string())?;
        context.background_spawn(async move { look_up.finish() }).await
    }

    /// Returns whose hooks have to be looked up in the repository with the top folder `top_folder` before an agent's operation, or `None` while agents may run
    /// programs (GITBASE-101).
    pub(crate) fn hooks_to_look_up(&self, top_folder: &Path, app: &App) -> Option<(Arc<dyn OperationRunner>, PathBuf)> {
        if AgentPermissions::is_on(app, &RUN_PROGRAMS) {
            return None;
        }
        self.operation_runner.as_ref().map(|runner| (Arc::clone(runner), top_folder.to_path_buf()))
    }

    /// Checks at the turn of the operation of `claim` in the repository with the top folder `top_folder` what can change up to the last moment, after the
    /// look-up; `has_hooks` says whether that looked at the hooks.
    ///
    /// # Errors
    ///
    /// Returns why the operation may not start.
    pub(crate) fn check_turn(&self, claim: &AgentClaim, top_folder: &Path, has_hooks: bool, app: &App) -> Result<(), String> {
        if self.folder != claim.folder || !self.is_current_repository(top_folder) {
            return Err(STALE_OPERATION_PROBLEM.to_owned());
        }
        self.check_agent(claim.command, &claim.arguments, app)?;
        // Run Programs can have been switched off during the look-up, which then did not look at the hooks.
        if has_hooks { Ok(()) } else { AgentPermissions::check_waiting(app, &[&RUN_PROGRAMS]) }
    }

    /// Checks whether an agent could run `command` with `arguments` at this moment, as far as MCP and the permissions go.
    ///
    /// # Errors
    ///
    /// Returns why not, as the sentence that the agent gets.
    pub(crate) fn check_agent(&self, command: OperationCommand, arguments: &CommandArguments, app: &App) -> Result<(), String> {
        let needs = self.agent_needs(command, arguments, app).map_err(agent_refusal)?;
        AgentPermissions::check_waiting(app, &needs)
    }

    /// Returns the permissions that an agent needs now for the operation of `command` with `arguments`. The service answers this itself where it depends on
    /// the state, because nobody can ask it through the dispatcher while it is changed.
    ///
    /// # Errors
    ///
    /// Returns why no agent may have it done.
    pub(crate) fn agent_needs(
        &self,
        command: OperationCommand,
        arguments: &CommandArguments,
        app: &App,
    ) -> Result<Vec<&'static AgentPermission>, &'static str> {
        let discard_if = |is_needed: bool| if is_needed { vec![&DISCARD_UNSAVED_WORK] } else { Vec::new() };
        if matches!(command, OperationCommand::IgnoreAndUntrack | OperationCommand::IgnoreFile | OperationCommand::IgnoreExtension) {
            Ok(if self.is_gitignore_open(app) { Vec::new() } else { vec![&CHANGE_CLOSED_FILES] })
        } else if matches!(command, OperationCommand::KeepCurrent | OperationCommand::TakeIncoming) {
            Ok(discard_if(self.conflict_target_path(arguments.get("path")).is_some_and(|path| self.is_conflict_edited(&path))))
        } else if matches!(command, OperationCommand::CheckoutBranch | OperationCommand::CheckoutRemoteBranch) {
            Ok(discard_if(self.needs_discard_for_checkout(app)))
        } else if command == OperationCommand::NewBranch {
            Ok(discard_if(self.leaves_commit_for(arguments) && self.needs_discard_for_checkout(app)))
        } else if command == OperationCommand::DeleteRemoteBranch {
            Ok(vec![&PUSH])
        } else if command == OperationCommand::DeleteBranch {
            Ok(vec![&COMMIT])
        } else {
            CommandDispatcher::agent_needs(app, &command.command(), arguments)
        }
    }

    /// Returns whether the `.gitignore` in the top folder of the repository is open.
    fn is_gitignore_open(&self, app: &App) -> bool {
        self.state.snapshot().is_some_and(|snapshot| self.documents.read(app).find(&snapshot.top_folder.join(".gitignore")).is_some())
    }

    /// Returns whether making a branch with `arguments` checks out another place than the branch that is checked out.
    fn leaves_commit_for(&self, arguments: &CommandArguments) -> bool {
        let base = arguments.get("base-kind").zip(arguments.get("base")).and_then(|(kind, name)| BranchReference::from_kind_and_name(kind, name.to_owned()));
        let current = self.state.snapshot().and_then(|snapshot| snapshot.branch.clone()).map(BranchReference::Local);
        arguments.get("checkout") == Some("true") && (base.is_none() || base != current)
    }
}
