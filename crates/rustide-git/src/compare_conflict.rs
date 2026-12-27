//! The comparisons of the versions of a file in conflict (COMPARE-076, GITCONFLICT-020).

use std::{path::Path, rc::Rc};

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor_view::VersionName;
use rustide_user_interface::{CommandDispatcher, FileAccess};

use crate::{GitService, IndexStage, OngoingOperation, OngoingOperationKind, index_comparison::IndexComparison};

/// Compares two versions of a file in conflict.
pub(crate) const COMPARE_CONFLICT: CommandId = CommandId::new("git.compare-conflict");

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "path", description: "The absolute path of the file in conflict.", kind: ParameterKind::Path, is_required: true },
    CommandParameter {
        name: "sides",
        description: "What is compared: currentAndIncoming, or current or incoming with the common version.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Which versions of a file in conflict are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConflictSides {
    /// The current version with the incoming one.
    CurrentAndIncoming,
    /// The common version with the current one.
    Current,
    /// The common version with the incoming one.
    Incoming,
}

/// One version of a file in conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConflictVersion {
    /// The one that both sides come from.
    Common,
    /// The one of the user's own commits (GITCONFLICT-023).
    Current,
    /// The one of the other side.
    Incoming,
}

impl ConflictSides {
    /// Every choice.
    const ALL: [Self; 3] = [Self::CurrentAndIncoming, Self::Current, Self::Incoming];

    /// Returns the name that the command takes.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::CurrentAndIncoming => "currentAndIncoming",
            Self::Current => "current",
            Self::Incoming => "incoming",
        }
    }

    /// Returns what the tab of the comparison is kept as.
    pub(crate) const fn kept_as(self) -> &'static str {
        match self {
            Self::CurrentAndIncoming => "the current and the incoming version",
            Self::Current => "the common and the current version",
            Self::Incoming => "the common and the incoming version",
        }
    }

    /// Returns where Git has the version at the left and that at the right while `operation` is in progress, each with what it is called.
    pub(crate) fn versions(self, operation: Option<&OngoingOperation>) -> [(IndexStage, VersionName); 2] {
        let versions = match self {
            Self::CurrentAndIncoming => [ConflictVersion::Current, ConflictVersion::Incoming],
            Self::Current => [ConflictVersion::Common, ConflictVersion::Current],
            Self::Incoming => [ConflictVersion::Common, ConflictVersion::Incoming],
        };
        versions.map(|version| (version.stage(operation), version.name(operation)))
    }
}

impl ConflictVersion {
    /// Returns where Git has the version. In a rebase its "ours" is the side that the user's own commits are put on (GITCONFLICT-023).
    fn stage(self, operation: Option<&OngoingOperation>) -> IndexStage {
        let is_rebase = operation.is_some_and(|ongoing| ongoing.kind == OngoingOperationKind::Rebase);
        match (self, is_rebase) {
            (Self::Common, _) => IndexStage::Common,
            (Self::Current, false) | (Self::Incoming, true) => IndexStage::Ours,
            (Self::Current, true) | (Self::Incoming, false) => IndexStage::Theirs,
        }
    }

    /// Returns what the version is called: above its text with its branch or commit when `operation` tells it, and in the state without (COMPARE-101).
    fn name(self, operation: Option<&OngoingOperation>) -> VersionName {
        let name = match (self, operation) {
            (Self::Common, _) => VersionName::new("Common", "common"),
            (Self::Current, Some(ongoing)) => VersionName::new(format!("Current, {}", ongoing.current), "current"),
            (Self::Current, None) => VersionName::new("Current", "current"),
            (Self::Incoming, Some(ongoing)) => VersionName::new(format!("Incoming, {}", ongoing.incoming), "incoming"),
            (Self::Incoming, None) => VersionName::new("Incoming", "incoming"),
        };
        name.told_at_left()
    }
}

/// Registers the command that compares the versions of a file in conflict, which acts with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_compare_conflict(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let compared = service.downgrade();
    let command = Command::new(COMPARE_CONFLICT, "Compare Versions in Conflict")
        .with_icon("compare")
        .with_parameters(PARAMETERS)
        .with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = compared.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        let path = arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?;
        let named = arguments.get("sides").ok_or_else(|| "The sides are missing.".to_owned())?;
        let sides = ConflictSides::ALL.into_iter().find(|sides| sides.name() == named).ok_or_else(|| format!("There are no sides {named}."))?;
        known.update(run_app, |git, context| git.compare_conflict(path, sides, context))
    });
    CommandDispatcher::register(app, command, Some(run))
}

impl GitService {
    /// Shows the versions `sides` of the file in conflict at `path`.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared: there is no usable repository, the file is not in conflict there, or an agent may not use it.
    fn compare_conflict(&self, path: &str, sides: ConflictSides, context: &Context<'_, Self>) -> Result<(), String> {
        if Path::new(path).is_absolute() {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            FileAccess::now(context).check(Path::new(path), None)?;
        }
        let place = self.state().usable_snapshot()?.named_place(path)?.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
        self.compare_in_index(IndexComparison::Conflict(sides), &place, context)
    }
}
