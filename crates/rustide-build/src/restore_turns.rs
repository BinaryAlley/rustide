//! The [`RestoreTurns`] type.

use async_channel::Receiver;
use gpui::{App, Entity, Task};
use rustide_commands::CommandOrigin;
use rustide_user_interface::{PackageRestoreEnd, PackageTurn, PackageTurns};

use crate::restore_service::RestoreService;

/// What lets another feature change packages while no build and no restore runs (NUGET-058).
#[derive(Debug)]
pub(crate) struct RestoreTurns {
    /// What restores.
    service: Entity<RestoreService>,
}

impl RestoreTurns {
    /// Creates the turns that `service` gives.
    pub(crate) const fn new(service: Entity<RestoreService>) -> Self {
        Self { service }
    }
}

impl PackageTurns for RestoreTurns {
    fn check(&self, app: &App) -> Result<(), String> {
        self.service.read(app).check_can_restore(app)
    }

    fn take_turn(&self, app: &mut App) -> Receiver<PackageTurn> {
        self.service.update(app, RestoreService::take_turn)
    }

    fn needs_restore(&self, app: &mut App) -> Task<bool> {
        self.service.update(app, |service, context| service.needs_restore(context))
    }

    fn restore(&self, origin: CommandOrigin, app: &mut App) -> Result<Receiver<PackageRestoreEnd>, String> {
        self.service.update(app, |service, context| service.restore_in_turn(origin, context))
    }

    fn cancel_restore(&self, app: &mut App) {
        // Without a restore there is nothing to cancel.
        let _refusal = self.service.update(app, RestoreService::cancel).err();
    }
}
