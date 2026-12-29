//! The [`ToolbarControl`] type.

use std::{fmt, rc::Rc};

use gpui::{AnyElement, App, IntoElement, RenderOnce, Window};
use rustide_commands::CommandId;
use serde_json::{Value, json};

/// Draws a control.
type ControlRenderer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A control of a toolbar that a feature draws itself, such as a row of counters. It stands in the toolbar or in the bar with what did not fit
/// ([`OverflowingToolbar`](crate::OverflowingToolbar)) as a whole.
#[derive(Clone, IntoElement)]
pub struct ToolbarControl {
    /// The command that a click on the control runs. The control is implemented and enabled as this command is.
    pub(crate) command: CommandId,
    /// What the toolbar's state calls the control.
    kind: &'static str,
    /// Draws it.
    render: ControlRenderer,
}

impl ToolbarControl {
    /// Creates a control that `render` draws and that runs `command`. The state of the toolbar lists it as `kind`; what it shows is for the feature to say.
    pub fn new(command: CommandId, kind: &'static str, render: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { command, kind, render: Rc::new(render) }
    }

    /// Returns the control as state.
    pub(crate) fn state(&self) -> Value {
        json!({ "kind": self.kind })
    }
}

impl fmt::Debug for ToolbarControl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolbarControl").field("command", &self.command).field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl RenderOnce for ToolbarControl {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        (self.render)(window, app)
    }
}
