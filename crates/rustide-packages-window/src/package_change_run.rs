//! The [`PackageChangeRun`] type.

use std::{fmt, rc::Rc};

use async_channel::{Receiver, Sender};
use gpui::Context;
use rustide_commands::Guarded;
use rustide_user_interface::PackageTurns;

/// Why there is nothing to cancel.
pub(crate) const NOT_CHANGING: &str = "This window is not changing packages.";

/// A change of packages that runs or has ended, for whoever shows it (NUGET-091). What does the work is [`crate::package_change_work`], which goes on when the
/// window is closed, so that a project file never stays behind with a change that failed (NUGET-055).
pub(crate) struct PackageChangeRun {
    /// What it does now, or `None` once it has ended.
    step: Option<ChangeStep>,
    /// How it ended, with the message for whoever wanted it.
    end: Option<(ChangeResult, Guarded<String>)>,
    /// Closed when the change is to be cancelled.
    cancelling: Sender<()>,
    /// What restores the packages.
    turns: Rc<dyn PackageTurns>,
}

/// What a change does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeStep {
    /// It waits for a build, a restore or another change.
    Waiting,
    /// It works out what changes in each project, looks at the project files, and restores packages that are out of date.
    Preparing,
    /// The host works out what it leads to.
    TryingOut,
    /// It waits until somebody has read the preview.
    Previewing,
    /// It waits until somebody has read the licenses.
    AskingAboutLicenses,
    /// It writes the project file and the central one.
    Writing,
    /// The packages are restored with it.
    Restoring,
    /// The files get their former texts back, and the packages are restored with that.
    TakingBack,
}

/// How a change ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChangeResult {
    /// It was made.
    Succeeded,
    /// It was not made.
    Failed,
    /// Somebody did not want it any more, or declined a license.
    Cancelled,
}

impl PackageChangeRun {
    /// Creates a change that waits for its turn, with what is closed when it is to be cancelled.
    pub(crate) fn new(turns: Rc<dyn PackageTurns>) -> (Self, Receiver<()>) {
        let (cancelling, cancelled) = async_channel::bounded(1);
        (Self { step: Some(ChangeStep::Waiting), end: None, cancelling, turns }, cancelled)
    }

    /// Returns what it does now, or `None` once it has ended.
    pub(crate) const fn step(&self) -> Option<ChangeStep> {
        self.step
    }

    /// Returns how it ended with the message, or `None` while it runs.
    pub(crate) const fn end(&self) -> Option<&(ChangeResult, Guarded<String>)> {
        self.end.as_ref()
    }

    /// Notes that it does `step` now.
    pub(crate) fn go_on(&mut self, step: ChangeStep, context: &mut Context<'_, Self>) {
        self.step = Some(step);
        context.notify();
    }

    /// Notes that it has ended as `result` says, with `message`.
    pub(crate) fn finish(&mut self, result: ChangeResult, message: Guarded<String>, context: &mut Context<'_, Self>) {
        self.step = None;
        self.end = Some((result, message));
        context.notify();
    }

    /// Cancels it (NUGET-056). Before the file is written nothing changes; afterwards the file gets its former text back.
    ///
    /// # Errors
    ///
    /// Returns that it has ended, or is being taken back already.
    pub(crate) fn cancel(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let step = self.step.ok_or(NOT_CHANGING)?;
        if step == ChangeStep::TakingBack {
            return Err("The change is being taken back already.".to_owned());
        }
        self.cancelling.close();
        if matches!(step, ChangeStep::Preparing | ChangeStep::Restoring) {
            Rc::clone(&self.turns).cancel_restore(context);
        }
        Ok(())
    }

    /// Cancels it when its file is not written yet, because its window was closed (NUGET-090).
    pub(crate) fn leave(&mut self, context: &mut Context<'_, Self>) {
        let is_before_writing = match self.step {
            Some(ChangeStep::Waiting | ChangeStep::Preparing | ChangeStep::TryingOut | ChangeStep::Previewing | ChangeStep::AskingAboutLicenses) => true,
            Some(ChangeStep::Writing | ChangeStep::Restoring | ChangeStep::TakingBack) | None => false,
        };
        if is_before_writing && let Err(reason) = self.cancel(context) {
            tracing::debug!(%reason, "a change of packages was not canceled");
        }
    }
}

impl fmt::Debug for PackageChangeRun {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PackageChangeRun").field("step", &self.step).field("end", &self.end).finish_non_exhaustive()
    }
}

impl ChangeStep {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Preparing => "preparing",
            Self::TryingOut => "trying-out",
            Self::Previewing => "previewing",
            Self::AskingAboutLicenses => "asking-about-licenses",
            Self::Writing => "writing",
            Self::Restoring => "restoring",
            Self::TakingBack => "taking-back",
        }
    }
}

impl ChangeResult {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "canceled",
        }
    }
}
