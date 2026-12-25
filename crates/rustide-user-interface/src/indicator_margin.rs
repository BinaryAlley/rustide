//! The [`IndicatorMargin`] type.

use std::{collections::BTreeSet, fmt, path::Path, rc::Rc};

use gpui::{AnyView, App, Global};
use rustide_commands::MenuItem;

use crate::RegistrationError;

/// Does what a press of the left button in the margin beside a line of a file does.
pub type MarginPress = Rc<dyn Fn(&Path, u32, &mut App)>;

/// Returns the rows of the menu that a right click in the margin beside a line of a file opens.
pub type MarginMenu = Rc<dyn Fn(&Path, u32, &App) -> Vec<MenuItem>>;

/// Returns the lines of a file beside which resting the pointer opens a box.
pub type MarginBoxLines = Rc<dyn Fn(&Path, &App) -> BTreeSet<u32>>;

/// Creates the box for such a line of a file.
pub type MarginBox = Rc<dyn Fn(&Path, u32, &mut App) -> AnyView>;

/// The registered provider.
struct RegisteredMargin(Rc<IndicatorMargin>);

impl Global for RegisteredMargin {}

/// The extension point for what the pointer does in the margin left of the line numbers, where the icons of marks stand. The breakpoints use it
/// (BREAKPOINT-001, BREAKPOINT-010, BREAKPOINT-015, BREAKPOINT-020).
///
/// # What a feature provides
///
/// One margin, with [`register_indicator_margin`]. The icons in the margin are not part of it: they belong to the marks of the feature
/// ([`crate::TextMarkKind::margin_icon`]), which move with the text by themselves.
///
/// # What it gets
///
/// The path of the file whose text is shown and a line, counted from one, as the editor shows it at that moment. An editor inside another one, such as a peek
/// view, asks for the file that it shows itself.
///
/// # What it may rely on
///
/// - The editor asks only in files whose language says where a program can pause ([`rustide_editor::StructureProvider::knows_pause_places`]), and only for rows
///   in view.
/// - [`Self::press`] runs after the press was handled, so it may change the editor, best by running a command (AGENTS.md rule 22).
/// - The box shows after the usual time of a tooltip, below the pointer, and stays while the pointer is on the icon or in the box. The next key, press or turn
///   of the wheel elsewhere closes it.
///
/// # What it must do
///
/// Return at once from every function (AGENTS.md rule 24). [`Self::lines_with_box`] is called for every drawing.
pub struct IndicatorMargin {
    /// The name of the icon that is drawn in the row under the pointer when that row has no box (BREAKPOINT-010).
    pub pointed_icon: &'static str,
    /// Does what a press of the left button in the margin beside a line does.
    pub press: MarginPress,
    /// Returns the rows of the menu that a right click beside a line opens; without any there is no menu.
    pub menu: MarginMenu,
    /// Returns the lines of a file beside which resting the pointer opens a box.
    pub lines_with_box: MarginBoxLines,
    /// Creates the box for such a line.
    pub open_box: MarginBox,
}

impl fmt::Debug for IndicatorMargin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("IndicatorMargin").field("pointed_icon", &self.pointed_icon).finish_non_exhaustive()
    }
}

impl IndicatorMargin {
    /// Returns what is registered in `app`, if anything is.
    pub fn of(app: &App) -> Option<Rc<Self>> {
        app.try_global::<RegisteredMargin>().map(|registered| Rc::clone(&registered.0))
    }
}

/// Makes `margin` what the pointer does in the margin of every text editor of `app`. [`IndicatorMargin`] says what that means for the feature.
///
/// # Errors
///
/// Returns [`RegistrationError::IndicatorMarginTaken`] when a feature has registered one, because a press can mean only one thing.
pub fn register_indicator_margin(app: &mut App, margin: IndicatorMargin) -> Result<(), RegistrationError> {
    if app.has_global::<RegisteredMargin>() {
        return Err(RegistrationError::IndicatorMarginTaken);
    }
    app.set_global(RegisteredMargin(Rc::new(margin)));
    Ok(())
}
