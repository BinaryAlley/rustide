//! The [`DockingService`] type: the tool windows features registered, and where each one is.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    rc::Rc,
};

use gpui::{App, Context, EventEmitter, SharedString};
use rustide_commands::{CommandId, Guarded};
use serde_json::{Value, json};

use crate::{
    ActiveTheme, DefaultPlace, DockLayout, DockTarget, DockingError, FloatingBounds, GroupId, ModalDialog, MonitorId, SavableCheck, ToolWindowEntry,
    ToolWindowId, ToolWindowNavigation, ToolWindowSaving, ToolWindowText, WindowActivation, dock_node::SlidOutSize, share_number,
    text_field_in_use::TextFieldInUse, tool_window_in_use::ToolWindowInUse,
};

/// A tool window a feature registered, with the place it has when first shown.
#[derive(Clone)]
pub struct RegisteredToolWindow {
    /// The title and content.
    pub entry: ToolWindowEntry,
    /// Where it is the first time it is shown, and after Reset Window Layout.
    pub default_place: DefaultPlace,
    /// How it takes part in the navigation history, or `None` when it does not (NAVHIST-024).
    pub navigation: Option<ToolWindowNavigation>,
    /// How what is selected in it is saved, or `None` when Save Selected Items stays with the active document while the
    /// user works in it (FILECMD-020).
    pub saving: Option<ToolWindowSaving>,
    /// Says whether what is selected in it could ever be saved, or `None` when every item could (FILECMD-025).
    pub savable_check: Option<SavableCheck>,
    /// Its own command for each Edit menu command that it answers while the user works in it (MENUBAR-030).
    pub edit_commands: &'static [(CommandId, CommandId)],
    /// The text that it shows and that features can search, if there is one.
    pub text: Option<ToolWindowText>,
    /// Whether it is closed until something shows it for the first time, and again after Reset Window Layout, also when its default place is docked.
    pub is_closed_at_first: bool,
    /// What its command does before it shows the window, if anything.
    pub preparation: Option<ToolWindowPreparation>,
}

/// Gets a tool window ready for the user who asked for it ([`RegisteredToolWindow::with_preparation`]).
pub type ToolWindowPreparation = Rc<dyn Fn(&mut App)>;

impl RegisteredToolWindow {
    /// Returns the registration with the tool window taking part in the navigation history through `navigation`
    /// (NAVHIST-024).
    #[must_use]
    pub fn with_navigation(mut self, navigation: ToolWindowNavigation) -> Self {
        self.navigation = Some(navigation);
        self
    }

    /// Returns the registration with Save Selected Items applying to what is selected in the tool window, as `saving`
    /// says, while the user works in it (FILECMD-020).
    #[must_use]
    pub fn with_saving(mut self, saving: ToolWindowSaving) -> Self {
        self.saving = Some(saving);
        self
    }

    /// Returns the registration with `check` saying whether what is selected in the tool window could ever be saved, so
    /// that Save Selected Items does not name an item that could not, such as a folder (FILECMD-025).
    #[must_use]
    pub fn with_savable_check(mut self, check: SavableCheck) -> Self {
        self.savable_check = Some(check);
        self
    }

    /// Returns the registration with rows of the Edit menu acting on what is selected in the tool window while the user works in it (MENUBAR-030): each pair
    /// of `commands` is an Edit menu command and the tool window's command for it. [`crate::ToolWindowEditCommands`] has the contract.
    #[must_use]
    pub const fn with_edit_commands(mut self, commands: &'static [(CommandId, CommandId)]) -> Self {
        self.edit_commands = commands;
        self
    }

    /// Returns the registration with the tool window showing `text`, which features can search. [`ToolWindowText`] has the contract.
    #[must_use]
    pub fn with_text(mut self, text: ToolWindowText) -> Self {
        self.text = Some(text);
        self
    }

    /// Returns the registration with the tool window closed until something shows it, such as a search that has results, and after Reset Window Layout
    /// (FINDFILES-034).
    #[must_use]
    pub const fn closed_at_first(mut self) -> Self {
        self.is_closed_at_first = true;
        self
    }

    /// Returns the registration with `preparation` called each time the tool window's command is about to show it. The document or tool window that the user
    /// comes from still has the focus then, so a window that begins with something from there can read it (FINDFILES-005). Nothing is prepared when the window
    /// is shown in another way, as by going back to it in the navigation history.
    #[must_use]
    pub fn with_preparation(mut self, preparation: ToolWindowPreparation) -> Self {
        self.preparation = Some(preparation);
        self
    }
}

impl fmt::Debug for RegisteredToolWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RegisteredToolWindow")
            .field("entry", &self.entry)
            .field("default_place", &self.default_place)
            .field("navigation", &self.navigation)
            .field("saving", &self.saving)
            .field("edit_commands", &self.edit_commands)
            .field("text", &self.text)
            .field("is_closed_at_first", &self.is_closed_at_first)
            .finish_non_exhaustive()
    }
}

/// What the main window must do after the layout changed, beyond drawing it again, and what features must know of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockingEvent {
    /// Give the keyboard focus to this tool window, which was just shown.
    FocusRequested(ToolWindowId),
    /// Open the window position menu of this tool window (DOCK-004).
    PositionMenuRequested(ToolWindowId),
    /// The user or a command closed this tool window (DOCK-002). Reset Window Layout, which closes some too, is no reason for a feature to give up what is in
    /// them, so it does not say this.
    Closed(ToolWindowId),
    /// Bring the main window to the front and let the user go on working there: a floating window that had the keyboard closed, or lost what had its focus
    /// (DOCK-044).
    WorkGoesOnInMainWindow,
    /// The user moved or resized the window of this floating group. Nothing has to be drawn for that, so the observers of the service are not told.
    FloatingWindowMoved(GroupId),
}

/// The registered tool windows and their [`DockLayout`]. Every change comes from a command, so agents can make
/// the same changes (AGENTS.md rule 22).
///
/// A feature that wants a tool window to be seen, its own or that of another feature, has these ways:
///
/// - The user asks for the window: [`DockingService::show`] shows it, slides it out when it is auto-hidden, and moves the focus to it.
/// - Something that goes on by itself has news in it, such as a build that failed: [`DockingService::bring_forward`] puts it where it can be seen, sliding it
///   out when it is auto-hidden, and leaves the focus where the user works. A feature that only knows the identifier of another one's window takes
///   [`DockingError::UnknownToolWindow`] for an answer, because that feature may not be there.
/// - The user waits for something that ends with what is in the window: [`DockingService::show_to_waiting_user`] shows it with the focus while they are there
///   to see it. When an agent started that work, [`DockingService::bring_forward_beside_user`] shows it only where it is in nobody's way.
#[derive(Debug)]
pub struct DockingService {
    /// Where every tool window is.
    layout: DockLayout,
    /// The share of the main window a window docked along an edge takes.
    edge_share: f32,
    /// The registered tool windows, by identifier, in registration order of their identifiers.
    tool_windows: BTreeMap<ToolWindowId, RegisteredToolWindow>,
    /// The tool window last given the focus, which commands without a tool window argument act on.
    active: Option<ToolWindowId>,
    /// The auto-hidden tool window slid out over the main window, if any.
    slid_out: Option<ToolWindowId>,
    /// How often the windows were put back at their default places.
    reset_count: usize,
}

impl EventEmitter<DockingEvent> for DockingService {}

impl DockingService {
    /// Creates a service with no tool windows. A window docked along an edge takes `edge_share` of the main window.
    pub fn new(edge_share: f32) -> Self {
        Self { layout: DockLayout::new(edge_share), edge_share, tool_windows: BTreeMap::new(), active: None, slid_out: None, reset_count: 0 }
    }

    /// Returns the layout.
    pub const fn layout(&self) -> &DockLayout {
        &self.layout
    }

    /// Returns the registered tool window `id`.
    pub fn tool_window(&self, id: ToolWindowId) -> Option<&RegisteredToolWindow> {
        self.tool_windows.get(&id)
    }

    /// Returns every registered tool window identifier.
    pub fn tool_window_ids(&self) -> Vec<ToolWindowId> {
        self.tool_windows.keys().copied().collect()
    }

    /// Returns the registered tool window whose identifier is `text`.
    pub fn find(&self, text: &str) -> Option<ToolWindowId> {
        self.tool_windows.keys().copied().find(|id| id.as_str() == text)
    }

    /// Returns the active tool window.
    pub const fn active(&self) -> Option<ToolWindowId> {
        self.active
    }

    /// Returns the auto-hidden tool window slid out over the main window.
    pub const fn slid_out(&self) -> Option<ToolWindowId> {
        self.slid_out
    }

    /// Returns the width or height that the user has given to the window that is slid out, in logical pixels, or `None` when no window is slid out or nobody
    /// has resized that one: whoever draws it gives it the size that it has at first. It is shown smaller where the main window has less room (DOCK-060).
    pub fn slid_out_size(&self) -> Option<f32> {
        self.layout.slid_out_size(self.slid_out?)
    }

    /// Returns how often the windows were put back at their default places.
    pub(crate) const fn reset_count(&self) -> usize {
        self.reset_count
    }

    /// Returns whether the content of the tool window `id` can be seen in a main window: it is open, the selected tab of its group, and slid out when that is
    /// auto-hidden.
    pub fn is_shown(&self, id: ToolWindowId) -> bool {
        let is_in_front = self.layout.group_of(id).and_then(|group| self.layout.shown_window(group)) == Some(id);
        is_in_front && (!self.layout.is_auto_hidden(id) || self.slid_out == Some(id))
    }

    /// Adds the tool window `id` at its default place, shown unless it floats there or is closed at first.
    pub fn register(&mut self, id: ToolWindowId, tool_window: RegisteredToolWindow, context: &mut Context<'_, Self>) {
        add_to_layout(&mut self.layout, id, &tool_window);
        self.tool_windows.insert(id, tool_window);
        context.notify();
    }

    /// Makes `title` what the title bar of the tool window `id` shows, until it is called again (DOCK-047). The tab and the name on the edge of the main window
    /// keep their short title, so that they do not change their width; [`Self::set_tab_title`] changes that one. Nothing else changes: not the layout, and
    /// not the focus.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered.
    pub fn set_title(&mut self, id: ToolWindowId, title: impl Into<SharedString>, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.set_guarded_title(id, Guarded::open(title.into()), context)
    }

    /// Does what [`Self::set_title`] does with a title that can name something which is kept from AI agents, such as a text that was selected in a sensitive
    /// output. The state has the short title in place of one that not everybody may read.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered.
    pub fn set_guarded_title(&mut self, id: ToolWindowId, title: Guarded<SharedString>, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let registered = self.tool_windows.get_mut(&id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        if registered.entry.set_title(title) {
            context.notify();
        }
        Ok(())
    }

    /// Makes `title` the short title of the tool window `id`, which its tab and its name on the edge of the main window show, until it is called again
    /// (DOCK-047). It is for a window that is named after what it shows, and the tab takes the width that the new title needs. The title bar keeps its own
    /// title ([`Self::set_title`]), and nothing else changes: not the layout, and not the focus.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered.
    pub fn set_tab_title(&mut self, id: ToolWindowId, title: impl Into<SharedString>, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let registered = self.tool_windows.get_mut(&id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        if registered.entry.set_tab_title(title.into()) {
            context.notify();
        }
        Ok(())
    }

    /// Shows `id` where it was, selects it in its group, slides it out when its group is auto-hidden, and asks for the
    /// focus to move to it.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered.
    pub fn show(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let place = self.registered(id)?.default_place;
        self.layout.show(id, place);
        self.slid_out = self.layout.is_auto_hidden(id).then_some(id);
        self.active = Some(id);
        Self::request_focus(id, context);
        context.notify();
        Ok(())
    }

    /// Brings `id` forward without disturbing the user: it opens where it last was and becomes the selected tab of its group (BUILD-052). An auto-hidden one
    /// slides out and stays auto-hidden (BUILD-050), in place of the one that is out, since only one can be. It stays out until the user goes on
    /// elsewhere with the mouse (DOCK-061), or another window takes its place or gets the focus. A docked one slides in the one that is out over the edge it is
    /// docked at, which would cover it (BUILD-051); one that is out at another edge stays out.
    ///
    /// The user goes on working where they are: the active window, the focus, the window of the operating system in front and the navigation history stay as
    /// they are, and no [`DockingEvent`] is emitted. There is one exception: when the tool window the user works in goes out of sight, because
    /// `id` covers it in their group or it slides in for `id`, the focus moves on to `id`, since nobody can go on typing into something that is not there.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered; nothing has changed then.
    pub fn bring_forward(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        if self.put_in_front(id, context)? {
            self.active = Some(id);
            Self::request_focus(id, context);
        }
        context.notify();
        Ok(())
    }

    /// Brings `id` forward as [`Self::bring_forward`] does, unless the tool window the user works in would go out of sight for it, or `id` would slide out
    /// over it because it is hidden at the edge at which that one is docked: then nothing changes. It is for what an agent started, which takes neither the
    /// focus nor the window in front from the user (TESTEXP-032).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered; nothing has changed then.
    pub fn bring_forward_beside_user(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let before = (self.layout.clone(), self.slid_out);
        let is_out_of_sight = self.put_in_front(id, context)?;
        let in_use = ToolWindowInUse::current(context).filter(|current| *current != id);
        let is_slid_over = self.slid_out == Some(id) && in_use.is_some_and(|current| self.layout.share_edge(current, id));
        if is_out_of_sight || is_slid_over {
            (self.layout, self.slid_out) = before;
            return Ok(());
        }
        context.notify();
        Ok(())
    }

    /// Shows `id` as [`Self::show`] does to a user who waited for what is in it, such as the errors that kept their tests from running (TESTEXP-032). While
    /// they work in another program or a dialog is open, it only comes forward as with [`Self::bring_forward`], so that no key they press goes where they do
    /// not look.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered; nothing has changed then.
    pub fn show_to_waiting_user(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let is_user_here = context.windows().is_empty() || WindowActivation::is_any_active(context);
        if is_user_here && !ModalDialog::is_any_open(context) { self.show(id, context) } else { self.bring_forward(id, context) }
    }

    /// Puts `id` in front as [`Self::bring_forward`] says, without telling anybody, and returns whether the tool window the user works in went out of sight for
    /// it.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered; nothing has changed then.
    fn put_in_front(&mut self, id: ToolWindowId, app: &App) -> Result<bool, DockingError> {
        let place = self.registered(id)?.default_place;
        let in_front = self.layout.group_of(id).and_then(|group| self.layout.shown_window(group));
        self.layout.show(id, place);
        let is_auto_hidden = self.layout.is_auto_hidden(id);
        let covered = in_front.filter(|_| !is_auto_hidden);
        let slid_in = self.slid_out.take_if(|out| is_auto_hidden || self.layout.share_edge(*out, id));
        if is_auto_hidden {
            self.slid_out = Some(id);
        }
        let in_use = ToolWindowInUse::current(app).filter(|current| *current != id);
        Ok(in_use.is_some() && [covered, slid_in].contains(&in_use))
    }

    /// Returns whether the window of the floating group `group` takes the focus when it opens: only when it shows the active tool window, and not when that
    /// was brought forward while the user works elsewhere.
    pub(crate) fn takes_focus_when_opened(&self, group: GroupId) -> bool {
        self.active.is_some() && self.layout.group(group).and_then(|found| self.layout.shown_window(found)) == self.active
    }

    /// Records that `id` received the focus; slides in any other auto-hidden window.
    pub fn set_active(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) {
        if self.active != Some(id) || self.slid_out.is_some_and(|slid_out| slid_out != id) {
            self.active = Some(id);
            if self.slid_out != Some(id) {
                self.slid_out = None;
            }
            context.notify();
        }
    }

    /// Slides in the auto-hidden window that is out, if any.
    pub fn slide_in(&mut self, context: &mut Context<'_, Self>) {
        if self.slid_out.take().is_some() {
            context.notify();
        }
    }

    /// Closes `id` (DOCK-002, DOCK-004).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not in the layout.
    pub fn close(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.layout.close(id)?;
        if self.slid_out == Some(id) {
            self.slid_out = None;
        }
        if self.active == Some(id) {
            self.active = None;
        }
        ToolWindowInUse::leave_tool_window(context, id);
        context.emit(DockingEvent::Closed(id));
        context.notify();
        Ok(())
    }

    /// Closes every open window of the tab group that `id` is in (OPTENV-022). Each keeps its place, as when it is closed alone.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is in no group.
    pub fn close_group_of(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let group = self.layout.group_of(id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        for open in self.layout.open_windows(group) {
            self.close(open, context)?;
        }
        Ok(())
    }

    /// Auto-hides the group of `id`, or pins it back (DOCK-002).
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::toggle_auto_hide`].
    pub fn toggle_auto_hide(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.layout.toggle_auto_hide(id)?;
        self.slid_out = None;
        if self.layout.is_auto_hidden(id) {
            ToolWindowInUse::leave_tool_window(context, id);
        }
        context.notify();
        Ok(())
    }

    /// Moves `id` to `target`.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] for an unregistered window and the errors of [`DockLayout::dock`].
    pub fn dock(&mut self, id: ToolWindowId, target: DockTarget, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.registered(id)?;
        self.layout.dock(id, target)?;
        self.slid_out = None;
        self.active = Some(id);
        Self::request_focus(id, context);
        context.notify();
        Ok(())
    }

    /// Moves all windows of the group that `id` is in to `target` (DOCK-055). The one in view has the focus then.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is in no group and the errors of [`DockLayout::dock_group`].
    pub fn dock_group_of(&mut self, id: ToolWindowId, target: DockTarget, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let group = self.layout.group_of(id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        let (group, shown) = (group.id, self.layout.shown_window(group));
        self.layout.dock_group(group, target)?;
        self.slid_out = None;
        if let Some(in_view) = shown {
            self.active = Some(in_view);
            Self::request_focus(in_view, context);
        }
        context.notify();
        Ok(())
    }

    /// Floats `id` at `bounds`.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::float`].
    pub fn float(&mut self, id: ToolWindowId, bounds: FloatingBounds, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.layout.float(id, bounds)?;
        self.slid_out = None;
        context.notify();
        Ok(())
    }

    /// Floats `id` at `bounds` of `monitor`.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::float`].
    pub fn float_on(&mut self, id: ToolWindowId, bounds: FloatingBounds, monitor: MonitorId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.float(id, bounds, context)?;
        match self.layout.group_of(id).map(|group| group.id) {
            Some(group) => self.layout.set_monitor(group, monitor),
            None => Ok(()),
        }
    }

    /// Docks a floating `id` back where it came from.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] for an unregistered window and the errors of
    /// [`DockLayout::dock_back`].
    pub fn dock_back(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let place = self.registered(id)?.default_place;
        self.layout.dock_back(id, place)?;
        Self::request_focus(id, context);
        context.notify();
        Ok(())
    }

    /// Records the new bounds of a floating group.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::move_floating`].
    pub fn move_floating(&mut self, group: GroupId, bounds: FloatingBounds) -> Result<(), DockingError> {
        self.layout.move_floating(group, bounds)
    }

    /// Records the monitor that the window of a floating group is on.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::set_monitor`].
    pub fn set_monitor(&mut self, group: GroupId, monitor: MonitorId) -> Result<(), DockingError> {
        self.layout.set_monitor(group, monitor)
    }

    /// Moves a splitter.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`DockLayout::resize`].
    pub fn resize(&mut self, path: &[usize], index: usize, share: f32, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.layout.resize(path, index, share)?;
        context.notify();
        Ok(())
    }

    /// Gives the window that is slid out `size` logical pixels of width or height, rounded to whole ones and at least the least size of the theme (DOCK-060).
    /// It slides out with that size from then on, which is kept with the layout. No other window changes, and neither does its docked group.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::NoSlidOutWindow`] when no window is slid out.
    pub fn resize_slid_out(&mut self, size: f32, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let id = self.slid_out.ok_or(DockingError::NoSlidOutWindow)?;
        let smallest = ActiveTheme::of(context).metrics.slid_out_smallest_size.get();
        self.layout.set_slid_out_size(id, size.max(smallest).min(SlidOutSize::LARGEST).round());
        context.notify();
        Ok(())
    }

    /// Asks the main window to open the window position menu of `id`.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when `id` is not open.
    pub fn request_position_menu(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        if !self.layout.is_open(id) {
            return Err(DockingError::UnknownToolWindow { id: id.to_string() });
        }
        self.active = Some(id);
        context.emit(DockingEvent::PositionMenuRequested(id));
        Ok(())
    }

    /// Puts every registered tool window back at its default place, as at the first start: open, but for those that float there or are closed at first
    /// (DOCK-036).
    pub fn reset(&mut self, context: &mut Context<'_, Self>) {
        self.layout = DockLayout::new(self.edge_share);
        for (id, tool_window) in &self.tool_windows {
            add_to_layout(&mut self.layout, *id, tool_window);
        }
        self.reset_count = self.reset_count.saturating_add(1);
        self.go_on_with_other_layout(context);
    }

    /// Puts every registered tool window where it is in `stored`, a layout of an earlier run. One that `stored` does not know takes no room away from the
    /// others (DOCK-050), and one that nobody has registered keeps its place in it until somebody does.
    pub(crate) fn restore(&mut self, stored: DockLayout, context: &mut Context<'_, Self>) {
        self.layout = stored;
        self.layout.set_edge_share(self.edge_share);
        let is_placed = |id: ToolWindowId, tool_window: &RegisteredToolWindow| !tool_window.is_closed_at_first || self.layout.is_absent(id);
        let placed = self.tool_windows.iter().filter(|(id, tool_window)| is_placed(**id, tool_window));
        let mut waiting: Vec<(ToolWindowId, DefaultPlace)> = placed.map(|(id, tool_window)| (*id, tool_window.default_place)).collect();
        while !waiting.is_empty() {
            let ids: BTreeSet<ToolWindowId> = waiting.iter().map(|(id, _)| *id).collect();
            // A window that belongs beside another one comes after that, unless they belong beside each other.
            let (behind, ready): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|(_, place)| matches!(place, DefaultPlace::TabAfter(id) if ids.contains(id)));
            let (ready, behind) = if ready.is_empty() { (behind, ready) } else { (ready, behind) };
            for (id, place) in ready {
                self.layout.add_to_restored(id, place);
            }
            waiting = behind;
        }
        self.go_on_with_other_layout(context);
    }

    /// Takes note that the layout is another one now: no window is slid out, and nobody works in a window that is closed.
    fn go_on_with_other_layout(&mut self, context: &mut Context<'_, Self>) {
        self.slid_out = None;
        self.active = self.active.filter(|id| self.layout.is_open(*id));
        for id in self.tool_windows.keys().filter(|id| !self.layout.is_open(**id)) {
            ToolWindowInUse::leave_tool_window(context, *id);
        }
        context.notify();
    }

    /// Returns the docking state automation shows: the layout, the registered windows, the active and slid-out ones, and the size that the slid-out one was
    /// resized to. A title that not everybody may read is replaced by the short one, whoever reads.
    pub fn to_json(&self) -> Value {
        json!({
            "layout": self.layout.to_json(),
            "toolWindows": self.tool_windows.iter().map(|(id, tool_window)| json!({
                "id": id.as_str(),
                "title": tool_window.entry.told_title().as_ref(),
                "tabTitle": tool_window.entry.tab_title().as_ref(),
                "isOpen": self.layout.is_open(*id),
            })).collect::<Vec<_>>(),
            "active": self.active.map(ToolWindowId::as_str),
            "slidOut": self.slid_out.map(ToolWindowId::as_str),
            "slidOutSize": self.slid_out_size().map(share_number),
        })
    }

    /// Asks for the focus to move to the tool window `id`; the user works in it from now on, with or without a window.
    fn request_focus(id: ToolWindowId, context: &mut Context<'_, Self>) {
        ToolWindowInUse::enter(context, id);
        TextFieldInUse::leave(context);
        context.emit(DockingEvent::FocusRequested(id));
    }

    /// Returns the registered tool window `id`, or an error.
    fn registered(&self, id: ToolWindowId) -> Result<&RegisteredToolWindow, DockingError> {
        self.tool_windows.get(&id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })
    }
}

/// Puts the tool window `id` at its default place in `layout`, unless it is closed at first: such a window gets its place when it is shown.
fn add_to_layout(layout: &mut DockLayout, id: ToolWindowId, tool_window: &RegisteredToolWindow) {
    if !tool_window.is_closed_at_first {
        layout.add(id, tool_window.default_place);
    }
}

#[cfg(test)]
#[path = "../tests/unit/docking_service.rs"]
mod tests;
