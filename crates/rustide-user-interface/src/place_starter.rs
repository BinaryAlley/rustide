//! The [`PlaceStarter`] type.

use std::{fmt, rc::Rc};

use gpui::{App, Global};

use crate::{RegistrationError, RunPlace};

/// What is registered with [`register_place_starter`].
struct RegisteredStarter(Rc<PlaceStarter>);

impl Global for RegisteredStarter {}

/// Says whether the startup item can be started now.
pub type PlaceStartEnablement = Rc<dyn Fn(&App) -> bool>;

/// Returns, as a sentence, what keeps the startup item from being started now.
pub type PlaceStartCheck = Rc<dyn Fn(&App) -> Result<(), String>>;

/// Starts the startup item, which runs to the place, and returns the number of the start, or why nothing was started.
pub type PlaceStart = Rc<dyn Fn(RunPlace, &mut App) -> Result<u64, String>>;

/// The extension point by which the feature that starts programs lets other features start the startup item under the debugger so that it runs to a place in
/// the source (DEBUGRUN-120). Run To Cursor uses it without a session, and so neither feature has to know the other (AGENTS.md rule 57).
///
/// # What the feature that starts programs provides
///
/// One starter, with [`register_place_starter`]. It does what the command that starts a session does: it builds first, starts nothing when the build fails, and
/// tells the user the same. While the build runs, the place follows the edits of its file. The session is begun with [`crate::DebugService::begin_to`].
///
/// # What a feature may rely on
///
/// - [`Self::can_start`] is what enables the command that starts a session without a program that is debugged, and may be asked for every drawing.
/// - [`Self::check`] finds everything that is known before the build. [`Self::start`] checks the same again.
/// - Everything is done on behalf of whoever is behind the call. The starter does not know which files an agent may use: a feature that starts for somebody
///   checks the place first (DEBUGRUN-123).
///
/// Without a registered starter no program can be started, and a feature says so.
pub struct PlaceStarter {
    /// Says whether the startup item can be started now.
    pub can_start: PlaceStartEnablement,
    /// Returns what keeps it from being started now.
    pub check: PlaceStartCheck,
    /// Starts it.
    pub start: PlaceStart,
}

impl PlaceStarter {
    /// Returns what is registered in `app`, if anything is.
    pub fn of(app: &App) -> Option<Rc<Self>> {
        app.try_global::<RegisteredStarter>().map(|registered| Rc::clone(&registered.0))
    }
}

impl fmt::Debug for PlaceStarter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PlaceStarter").finish_non_exhaustive()
    }
}

/// Makes `starter` what starts the startup item to a place in `app`. [`PlaceStarter`] says what that means for the feature.
///
/// # Errors
///
/// Returns [`RegistrationError::PlaceStarterTaken`] when a feature has registered one, because there is one startup item.
pub fn register_place_starter(app: &mut App, starter: PlaceStarter) -> Result<(), RegistrationError> {
    if app.has_global::<RegisteredStarter>() {
        return Err(RegistrationError::PlaceStarterTaken);
    }
    app.set_global(RegisteredStarter(Rc::new(starter)));
    Ok(())
}
