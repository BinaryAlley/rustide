//! Bringing Rustide to the front when the debugged program pauses, and the setting that says whether it comes (DEBUGRUN-004, OPTDEBUG-001).

use gpui::App;
use rustide_user_interface::{DebugService, RegistrationError, Setting, SettingsRegistry, WindowActivation};

/// Whether Rustide comes to the front when the debugged program pauses (DEBUGRUN-004, OPTDEBUG-001).
pub(crate) const BRING_TO_FRONT_ON_PAUSE: Setting<bool> = Setting {
    name: "debug.bring-to-front-on-pause",
    default: true,
    description: "Whether Rustide comes to the front when the debugged program pauses while you work in another program. While you work in Rustide, nothing changes. An operating system that does not let a program come forward by itself shows only that Rustide asks for attention.",
};

/// Registers the setting, and brings Rustide to the front from now on each time the debugged program pauses, whoever let it run, while the setting is on.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateSetting`] when the setting is registered already.
pub(crate) fn register_front_on_pause(app: &mut App) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &BRING_TO_FRONT_ON_PAUSE).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let debug = DebugService::global(app);
    // The service tells more than once of the same pause, and a user who has gone back to the other program since must not be called again.
    let mut answered_pause = None;
    app.observe(&debug, move |service, observer_app| {
        let pause = service.read(observer_app).paused_frames().map(|(number, _)| number);
        let is_new = pause.is_some() && pause != answered_pause;
        answered_pause = pause;
        if is_new && SettingsRegistry::get(observer_app, &BRING_TO_FRONT_ON_PAUSE) {
            WindowActivation::bring_to_front(observer_app);
        }
    })
    .detach();
    Ok(())
}
