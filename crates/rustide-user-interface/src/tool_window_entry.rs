//! The [`ToolWindowEntry`] type.

use std::{fmt, rc::Rc};

use gpui::{AnyView, App, Entity, FocusHandle, Focusable, Render, SharedString, Subscription};
use rustide_commands::Guarded;

/// Calls the given function each time a tool window's view notifies, for as long as the subscription is kept.
type ToolWindowObserver = Rc<dyn Fn(&mut App, Rc<dyn Fn(&mut App)>) -> Subscription>;

/// A tool window a feature contributes: its title and its content view. The shell draws the frame around it. The title it is created with is its short one,
/// which its tabs always show; [`crate::DockingService::set_title`] gives the title bar another one.
#[derive(Clone)]
pub struct ToolWindowEntry {
    /// The title shown in the frame's title bar. It can name something that is kept from AI agents.
    title: Guarded<SharedString>,
    /// The short title shown on the tab and on the edge of the main window. It can name something that is kept from AI agents too.
    tab_title: Guarded<SharedString>,
    /// The title that the entry was created with, which stands for a short one that not everybody may read.
    first_title: SharedString,
    /// The content.
    view: AnyView,
    /// The content's focus handle; the window is active while it holds the focus.
    focus_handle: FocusHandle,
    /// Watches the view for changes.
    observe: ToolWindowObserver,
}

impl fmt::Debug for ToolWindowEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ToolWindowEntry").field("title", &self.title).finish_non_exhaustive()
    }
}

impl ToolWindowEntry {
    /// Creates an entry titled `title` showing `view`.
    pub fn new<V: Render + Focusable>(title: impl Into<SharedString>, view: &Entity<V>, app: &App) -> Self {
        let observed_view = view.clone();
        let first_title = title.into();
        Self {
            title: Guarded::open(first_title.clone()),
            tab_title: Guarded::open(first_title.clone()),
            first_title,
            view: view.clone().into(),
            focus_handle: view.read(app).focus_handle(app),
            observe: Rc::new(move |observer_app, callback| observer_app.observe(&observed_view, move |_, changed_app| callback(changed_app))),
        }
    }

    /// Returns the title that the title bar shows, for drawing it. What a state tells is [`Self::told_title`].
    pub const fn title(&self) -> &SharedString {
        self.title.unguarded()
    }

    /// Returns the title for whoever asks: that of the title bar, or the short one in place of a title that names something which is kept from AI agents.
    pub const fn told_title(&self) -> &SharedString {
        if self.title.needs().is_empty() { self.title.unguarded() } else { self.told_tab_title() }
    }

    /// Returns the short title that the tab and the name on the edge of the main window show (DOCK-047), for drawing it. What a state tells is
    /// [`Self::told_tab_title`].
    pub const fn tab_title(&self) -> &SharedString {
        self.tab_title.unguarded()
    }

    /// Returns the short title for whoever asks: that of the tab, or the one that the window was registered with in place of a title that names something which
    /// is kept from AI agents.
    pub const fn told_tab_title(&self) -> &SharedString {
        if self.tab_title.needs().is_empty() { self.tab_title.unguarded() } else { &self.first_title }
    }

    /// Makes `title` what the title bar shows, and returns whether it was something else before.
    pub(crate) fn set_title(&mut self, title: Guarded<SharedString>) -> bool {
        let is_new = self.title != title;
        self.title = title;
        is_new
    }

    /// Makes `title` the short title that the tab and the name on the edge of the main window show, and returns whether it was something else before.
    pub(crate) fn set_tab_title(&mut self, title: Guarded<SharedString>) -> bool {
        let is_new = self.tab_title != title;
        self.tab_title = title;
        is_new
    }

    /// Returns the content view.
    pub const fn view(&self) -> &AnyView {
        &self.view
    }

    /// Returns the content's focus handle.
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Calls `callback` each time the content view notifies, while the returned subscription is kept.
    pub(crate) fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Subscription {
        (self.observe)(app, callback)
    }
}
