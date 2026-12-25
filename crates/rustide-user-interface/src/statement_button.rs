//! The [`StatementButton`] type.

use std::{fmt, path::Path, rc::Rc};

use gpui::{App, Global};

use crate::RegistrationError;

/// Says whether the button is to be there now.
pub type StatementButtonPresence = Rc<dyn Fn(&App) -> bool>;

/// Does what a click of the button beside a line of a file does.
pub type StatementButtonPress = Rc<dyn Fn(&Path, u32, &mut App)>;

/// The registered button.
struct RegisteredButton(Rc<StatementButton>);

impl Global for RegisteredButton {}

/// The extension point for a small button that stands left of the first statement of the line under the pointer, over the text of an editor. Running to a click
/// uses it (DEBUGRUN-122).
///
/// # What a feature provides
///
/// One button, with [`register_statement_button`].
///
/// # What it gets
///
/// The path of the file whose text is shown and a line, counted from one, as the editor shows it at that moment, as [`crate::IndicatorMargin`] does.
///
/// # What it may rely on
///
/// - The editor asks only in files whose language says where a program can pause ([`rustide_editor::StructureProvider::knows_pause_places`]), and shows the
///   button only beside lines on which a statement begins. It works out where the statements are in the background, and only while the button is to be there.
/// - The button goes when the pointer leaves the line or the text, and while a mouse button is held.
/// - [`Self::press`] runs after the click was handled, so it may change the editor, best by running a command (AGENTS.md rule 22). The click leaves the caret
///   and the selection alone.
/// - An editor that is drawn again asks [`Self::is_shown`] again. The debugging session and the settings have the editors drawn again when they change.
///
/// # What it must do
///
/// Return at once from every function (AGENTS.md rule 24). [`Self::is_shown`] is called for every drawing and every movement of the pointer.
pub struct StatementButton {
    /// The name of its icon.
    pub icon: &'static str,
    /// What its tooltip says.
    pub tooltip: &'static str,
    /// Says whether it is to be there now.
    pub is_shown: StatementButtonPresence,
    /// Does what a click of it does.
    pub press: StatementButtonPress,
}

impl fmt::Debug for StatementButton {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("StatementButton").field("icon", &self.icon).field("tooltip", &self.tooltip).finish_non_exhaustive()
    }
}

impl StatementButton {
    /// Returns what is registered in `app`, if anything is.
    pub fn of(app: &App) -> Option<Rc<Self>> {
        app.try_global::<RegisteredButton>().map(|registered| Rc::clone(&registered.0))
    }
}

/// Makes `button` the one beside the statements of every text editor of `app`. [`StatementButton`] says what that means for the feature.
///
/// # Errors
///
/// Returns [`RegistrationError::StatementButtonTaken`] when a feature has registered one, because there is room for one.
pub fn register_statement_button(app: &mut App, button: StatementButton) -> Result<(), RegistrationError> {
    if app.has_global::<RegisteredButton>() {
        return Err(RegistrationError::StatementButtonTaken);
    }
    app.set_global(RegisteredButton(Rc::new(button)));
    Ok(())
}
