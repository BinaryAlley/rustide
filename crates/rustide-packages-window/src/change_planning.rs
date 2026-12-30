//! The [`ChangePlanning`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use async_channel::Receiver;
use gpui::{AsyncApp, Entity};
use rustide_commands::{CommandOrigin, Guarded};
use rustide_user_interface::{FileAccess, PackageTurn, PackageTurns, SolutionService, StatusMessage};

use crate::{
    bounded_work::until_closed,
    change_report::ChangeReport,
    package_change_run::{ChangeResult, ChangeStep, PackageChangeRun},
    package_change_work::{PackageChangeWork, show_end},
    package_host::PackageHost,
    packages_permission::ASK_PACKAGE_SOURCES,
    planned_changes::PlannedChanges,
    wanted_change::{PlanRefusal, WantedChange},
};

/// What the status bar says while a change is worked out.
const PREPARING: &str = "Preparing the change of packages...";

/// Waits for the turn of a [`WantedChange`], works out in the background what it does in each project (NUGET-102), and has [`PackageChangeWork`] carry that
/// out.
pub(crate) struct ChangePlanning {
    /// What the command changes.
    pub(crate) wanted: Arc<WantedChange>,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
    /// How many solutions had been closed when the command ran. Another number means that the solution is gone.
    pub(crate) closing_count: u64,
    /// What shows how far it is.
    pub(crate) run: Entity<PackageChangeRun>,
    /// Closes when the change is to be cancelled.
    pub(crate) cancelled: Receiver<()>,
    /// The host that tries it out.
    pub(crate) host: Entity<PackageHost>,
    /// The solution with the projects.
    pub(crate) solution: Entity<SolutionService>,
    /// What restores the packages, one change at a time.
    pub(crate) turns: Rc<dyn PackageTurns>,
    /// Where it says what it does.
    pub(crate) report: Rc<ChangeReport>,
}

/// Why there is no plan.
#[derive(Debug)]
enum Unplanned {
    /// A project stands in the way.
    Refused(PlanRefusal),
    /// Somebody has cancelled the change.
    Cancelled,
    /// The solution was closed.
    SolutionClosed,
}

impl ChangePlanning {
    /// Works the change out and carries it out. The turn is kept until the very end, so that nothing builds or restores in between (NUGET-058).
    pub(crate) async fn carry_out(self, app: &mut AsyncApp) {
        match self.wait_and_plan(app).await {
            Ok((turn, plan)) => {
                let Self { run, cancelled, host, solution, turns, report, .. } = self;
                PackageChangeWork { plan, run, cancelled, host, solution, turns, report }.carry_out(app).await;
                drop(turn);
            }
            Err(unplanned) => self.tell_end(unplanned, app).await,
        }
    }

    /// Waits until nothing else builds, restores or changes packages, and works the change out then.
    async fn wait_and_plan(&self, app: &AsyncApp) -> Result<(PackageTurn, PlannedChanges), Unplanned> {
        let waiting = app.update(|turn_app| self.turns.take_turn(turn_app));
        let turn = until_closed(&self.cancelled, waiting.recv()).await.ok_or(Unplanned::Cancelled)?.map_err(|_| Unplanned::SolutionClosed)?;
        app.update(|step_app| {
            self.run.update(step_app, |run, context| run.go_on(ChangeStep::Preparing, context));
            StatusMessage::set(step_app, PREPARING);
        });
        Ok((turn, self.plan(app).await?))
    }

    /// Works out what changes in each project, once more whenever the solution has changed meanwhile (NUGET-099).
    async fn plan(&self, app: &AsyncApp) -> Result<PlannedChanges, Unplanned> {
        loop {
            let known = app.update(|session_app| {
                let solution = self.solution.read(session_app);
                let session = solution.session().filter(|_| solution.closing_count() == self.closing_count).cloned();
                session.zip(Some(FileAccess::of(session_app, self.origin)))
            });
            let (session, access) = known.ok_or(Unplanned::SolutionClosed)?;
            let (version, wanted, origin) = (session.version(), Arc::clone(&self.wanted), self.origin);
            let working = app.background_executor().spawn(async move {
                let followed = access.with_followed_folders();
                let is_usable = |project: &Path| followed.is_unrestricted() || followed.follow_in_folders(project).is_ok();
                wanted.planned(session, origin, &is_usable)
            });
            let planned = until_closed(&self.cancelled, working).await.ok_or(Unplanned::Cancelled)?;
            let is_current = app.update(|version_app| {
                let solution = self.solution.read(version_app);
                solution.closing_count() == self.closing_count && solution.session().is_some_and(|now| now.version() == version)
            });
            if is_current {
                return planned.map_err(Unplanned::Refused);
            }
        }
    }

    /// Says why the change was not begun. No file was touched, and no reason here names a package.
    async fn tell_end(&self, unplanned: Unplanned, app: &AsyncApp) {
        let (project, result, reason, errors) = match unplanned {
            Unplanned::Refused(PlanRefusal { project, reason }) => (project, ChangeResult::Failed, reason.clone(), vec![reason]),
            Unplanned::Cancelled => (PathBuf::new(), ChangeResult::Cancelled, "The change was canceled.".to_owned(), Vec::new()),
            Unplanned::SolutionClosed => (PathBuf::new(), ChangeResult::Cancelled, "The solution was closed.".to_owned(), Vec::new()),
        };
        let message = Guarded::new(format!("The packages were not changed. {reason}"), Some(&ASK_PACKAGE_SOURCES));
        show_end((&self.run, &self.report), &project, (result, message, errors), app).await;
    }
}
