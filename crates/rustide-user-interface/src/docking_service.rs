//! The [`DockingService`] type: the tool windows features registered, and where each one is.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, mem,
    rc::Rc,
};

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable as _, SharedString};
use rustide_commands::{CommandId, Guarded};
use serde_json::{Value, json};

use crate::{
    ActiveTheme, DefaultPlace, DockLayout, DockTarget, DockingError, FloatingBounds, FloatingGroup, FloatingHost, FloatingWindowSize, GroupId, ModalDialog,
    MonitorId, SavableCheck, SelectedKindReader, ToolWindowArrangement, ToolWindowEntry, ToolWindowHistory, ToolWindowId, ToolWindowNavigation,
    ToolWindowSaving, ToolWindowText, WindowActivation, dock_node::SlidOutSize, docking_commands::USUAL_FLOATING_BOUNDS, share_number, shown_drag::ShownDrag,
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
    /// The same for while projects are selected in it, or `None` when these are no different (MENUBAR-030).
    pub project_edit_commands: Option<&'static [(CommandId, CommandId)]>,
    /// Says what kind of item is selected in it, or `None` when the menus go by the active document while the user works in it (MENUBAR-052).
    pub selected_kind: Option<SelectedKindReader>,
    /// The text that it shows and that features can search, if there is one.
    pub text: Option<ToolWindowText>,
    /// The history of what the user types in it outside any text field, or `None` when Undo and Redo stay with the active document while the user works in it
    /// (UNDOREDO-010).
    pub history: Option<ToolWindowHistory>,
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

    /// Returns the registration with the rows of the Edit menu running `commands`, and no others, while projects are selected in the tool window, as
    /// [`Self::with_selected_kind`] says (MENUBAR-030).
    #[must_use]
    pub const fn with_project_edit_commands(mut self, commands: &'static [(CommandId, CommandId)]) -> Self {
        self.project_edit_commands = Some(commands);
        self
    }

    /// Returns the registration with the rows of the menus that are about a file or a project going by what is selected in the tool window while the user works
    /// in it, which `reader` says (MENUBAR-052). [`crate::SelectedKind`] has the contract.
    #[must_use]
    pub fn with_selected_kind(mut self, reader: SelectedKindReader) -> Self {
        self.selected_kind = Some(reader);
        self
    }

    /// Returns the registration with the tool window showing `text`, which features can search. [`ToolWindowText`] has the contract.
    #[must_use]
    pub fn with_text(mut self, text: ToolWindowText) -> Self {
        self.text = Some(text);
        self
    }

    /// Returns the registration with Undo and Redo acting on `history` while the user works in the tool window (UNDOREDO-010). [`ToolWindowHistory`] has the
    /// contract.
    #[must_use]
    pub fn with_history(mut self, history: ToolWindowHistory) -> Self {
        self.history = Some(history);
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
            .field("project_edit_commands", &self.project_edit_commands)
            .field("text", &self.text)
            .field("history", &self.history)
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

/// The arrangement of a feature while it is in force.
#[derive(Debug)]
struct ArrangementInForce {
    /// The arrangement.
    arrangement: ToolWindowArrangement,
    /// Where the tool windows are in the usual one, which is there again afterwards.
    usual: DockLayout,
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
///
/// A feature that has times in which the user needs other tool windows, such as debugging sessions, has an arrangement of its own for them:
/// [`ToolWindowArrangement`] has the contract.
#[derive(Debug)]
pub struct DockingService {
    /// Where every tool window is, in the arrangement in force.
    layout: DockLayout,
    /// The arrangement of a feature that is in force; `None` while it is the usual one.
    in_force: Option<ArrangementInForce>,
    /// Where the tool windows are in the arrangements of features that are not in force, by name. Some are only known from an earlier run.
    arrangements: BTreeMap<String, DockLayout>,
    /// How often another arrangement came into force.
    switch_count: usize,
    /// The floating groups that came with an arrangement while the user worked elsewhere, so that their windows open without the focus.
    opening_behind: BTreeSet<GroupId>,
    /// The share of the main window a window docked along an edge takes.
    edge_share: f32,
    /// What floating tool windows are in at first. It is decided once, before anything floats.
    floating_host: FloatingHost,
    /// The text field that the user went on in while its tool window changed between a panel and a window of the desktop, with that tool window (DOCK-071).
    carried_field: Option<(ToolWindowId, FocusHandle)>,
    /// The registered tool windows, by identifier, in registration order of their identifiers.
    tool_windows: BTreeMap<ToolWindowId, RegisteredToolWindow>,
    /// The tool window last given the focus, which commands without a tool window argument act on.
    active: Option<ToolWindowId>,
    /// The auto-hidden tool window slid out over the main window, if any.
    slid_out: Option<ToolWindowId>,
    /// How often the windows of the usual arrangement were put back at their default places.
    reset_count: usize,
    /// What shows of the drag of a tool window that goes on, for automation (DOCK-076).
    drag: Option<ShownDrag>,
}

impl EventEmitter<DockingEvent> for DockingService {}

impl DockingService {
    /// Creates a service with no tool windows. A window docked along an edge takes `edge_share` of the main window. Floating ones have windows of their own.
    pub fn new(edge_share: f32) -> Self {
        Self {
            layout: DockLayout::new(edge_share),
            in_force: None,
            arrangements: BTreeMap::new(),
            switch_count: 0,
            opening_behind: BTreeSet::new(),
            edge_share,
            floating_host: FloatingHost::OwnWindow,
            carried_field: None,
            tool_windows: BTreeMap::new(),
            active: None,
            slid_out: None,
            reset_count: 0,
            drag: None,
        }
    }

    /// Takes note of what shows of the drag of a tool window, or that there is none. Whoever shows the drag draws it, so nobody else has to be told.
    pub(crate) fn set_drag(&mut self, drag: Option<ShownDrag>) {
        self.drag = drag;
    }

    /// Returns the service with floating tool windows in `host`, for one that nothing was registered with yet (DOCK-070).
    #[must_use]
    pub const fn with_floating_host(mut self, host: FloatingHost) -> Self {
        self.floating_host = host;
        self
    }

    /// Returns the layout of the arrangement in force.
    pub const fn layout(&self) -> &DockLayout {
        &self.layout
    }

    /// Returns the layout of the usual arrangement, which is in force or will be again.
    pub(crate) fn usual_layout(&self) -> &DockLayout {
        self.in_force.as_ref().map_or(&self.layout, |in_force| &in_force.usual)
    }

    /// Returns the name and the layout of every arrangement but the usual one, also of those that no feature has used yet in this run.
    pub(crate) fn arrangements(&self) -> impl Iterator<Item = (&str, &DockLayout)> {
        let in_force = self.in_force.iter().map(|in_force| (in_force.arrangement.name, &self.layout));
        self.arrangements.iter().map(|(name, layout)| (name.as_str(), layout)).chain(in_force)
    }

    /// Returns the arrangement of a feature that is in force, or `None` while it is the usual one.
    pub fn arrangement(&self) -> Option<ToolWindowArrangement> {
        self.in_force.as_ref().map(|in_force| in_force.arrangement)
    }

    /// Returns how often another arrangement came into force. What acts on a pane or a tab, such as a drag, is over when this changes.
    pub(crate) const fn switch_count(&self) -> usize {
        self.switch_count
    }

    /// Returns what floating tool windows are in at first (DOCK-070). Where that is the main window, a single group can have a window of its own all the same
    /// ([`Self::undock_to_window`]).
    pub const fn floating_host(&self) -> FloatingHost {
        self.floating_host
    }

    /// Returns what the group `floating` is in: a window of the desktop where all are, or when the user has made one of its panel (DOCK-071).
    pub(crate) const fn host_of(&self, floating: &FloatingGroup) -> FloatingHost {
        match (self.floating_host, floating.window_size) {
            (FloatingHost::MainWindow, None) => FloatingHost::MainWindow,
            (FloatingHost::MainWindow, Some(_)) | (FloatingHost::OwnWindow, _) => FloatingHost::OwnWindow,
        }
    }

    /// Returns whether `id` floats in a window of the desktop, open or closed.
    pub(crate) fn is_in_own_window(&self, id: ToolWindowId) -> bool {
        self.floating_with(id).is_some_and(|floating| self.host_of(floating) == FloatingHost::OwnWindow)
    }

    /// Returns the floating group that `id` is in.
    fn floating_with(&self, id: ToolWindowId) -> Option<&FloatingGroup> {
        self.layout.floating().iter().find(|floating| floating.group.windows.contains(&id))
    }

    /// Returns the floating group `group` if it is a panel inside the main window and one of its tool windows is open.
    pub(crate) fn open_panel(&self, group: GroupId) -> Option<&FloatingGroup> {
        self.open_floating_group(group).filter(|floating| self.host_of(floating) == FloatingHost::MainWindow)
    }

    /// Returns the floating group `group` if one of its windows is open.
    pub(crate) fn open_floating_group(&self, group: GroupId) -> Option<&FloatingGroup> {
        self.layout.floating().iter().find(|floating| floating.group.id == group && !self.layout.open_windows(&floating.group).is_empty())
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

    /// Returns how often the windows of the usual arrangement were put back at their default places.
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
        self.set_guarded_tab_title(id, Guarded::open(title.into()), context)
    }

    /// Does what [`Self::set_tab_title`] does with a title that can name something which is kept from AI agents, such as a symbol of a file in a closed folder.
    /// The state has the title that the window was registered with in place of one that not everybody may read.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownToolWindow`] when no such tool window is registered.
    pub fn set_guarded_tab_title(&mut self, id: ToolWindowId, title: Guarded<SharedString>, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        let registered = self.tool_windows.get_mut(&id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        if registered.entry.set_tab_title(title) {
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
        self.raise(id);
        self.slid_out = self.layout.is_auto_hidden(id).then_some(id);
        self.active = Some(id);
        self.request_focus(id, context);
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
            self.request_focus(id, context);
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
        self.raise(id);
        if let Some(current) = in_use {
            self.raise(current);
        }
        Ok(in_use.is_some() && [covered, slid_in].contains(&in_use))
    }

    /// Returns whether the window of the floating group `group` takes the focus when it opens: only when it shows the active tool window, and not when that
    /// was brought forward, or came with an arrangement, while the user works elsewhere.
    pub(crate) fn takes_focus_when_opened(&self, group: GroupId) -> bool {
        let comes_forward = self.active.is_some() && !self.opening_behind.contains(&group);
        comes_forward && self.layout.group(group).and_then(|found| self.layout.shown_window(found)) == self.active
    }

    /// Returns what gets the focus when the tool window `id` does: the text field in it that the user went on in while the window changed between a panel and
    /// a window of the desktop (DOCK-071), and otherwise the tool window itself. `None` when no such tool window is registered.
    pub(crate) fn focus_target(&self, id: ToolWindowId) -> Option<FocusHandle> {
        let carried = self.carried_field.as_ref().filter(|(tool_window, _)| *tool_window == id).map(|(_, field)| field.clone());
        carried.or_else(|| self.tool_windows.get(&id).map(|registered| registered.entry.focus_handle().clone()))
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
        self.raise(id);
        self.slid_out = None;
        self.active = Some(id);
        self.request_focus(id, context);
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
            self.raise(in_view);
            self.active = Some(in_view);
            self.request_focus(in_view, context);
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
        self.request_focus(id, context);
        context.notify();
        Ok(())
    }

    /// Makes a window of the desktop of the panel that `id` is in, with all its tabs, or of `id` alone when it is docked or hidden (DOCK-071). A closed one
    /// opens. When the user works in it, they go on in the window.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::NoPanels`] where floating tool windows are windows of the desktop anyway, [`DockingError::AlreadyInOwnWindow`] when `id` is in
    /// one already, and [`DockingError::UnknownToolWindow`] when it is not registered or in no group.
    pub fn undock_to_window(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.require_panels()?;
        let default_place = self.registered(id)?.default_place;
        let is_open = self.layout.is_open(id);
        if is_open && self.is_in_own_window(id) {
            return Err(DockingError::AlreadyInOwnWindow { id: id.to_string() });
        }
        if !self.layout.is_floating(id) {
            self.layout.float(id, USUAL_FLOATING_BOUNDS)?;
            self.slid_out = None;
        } else if !is_open {
            self.layout.show(id, default_place);
        }
        let metrics = ActiveTheme::of(context).metrics;
        let (least_width, least_height) = (metrics.floating_panel_smallest_width.get(), metrics.slid_out_smallest_size.get());
        let floating = self.floating_with(id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?;
        let (group, bounds) = (floating.group.id, floating.bounds);
        let as_panel = FloatingWindowSize { width: bounds.width.max(least_width), height: bounds.height.max(least_height) };
        let size = floating.window_size.unwrap_or(as_panel);
        self.layout.set_window_size(group, Some(size))?;
        if let Some(in_use) = self.in_use_in(group, context) {
            self.active = Some(in_use);
            self.opening_behind.remove(&group);
            self.carried_field = field_in_use(in_use, context);
        }
        context.notify();
        Ok(())
    }

    /// Makes a panel inside the main window again of the window that `id` is in, with all its tabs, in front of the others and at the place that it had as a
    /// panel (DOCK-071). When the user works in it, they go on in the panel.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::NoPanels`] where floating tool windows are never panels, [`DockingError::NotInOwnWindow`] when `id` is docked or in a panel, and
    /// [`DockingError::UnknownToolWindow`] when it is not registered.
    pub fn return_to_main_window(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        self.require_panels()?;
        let default_place = self.registered(id)?.default_place;
        let own = self.floating_with(id).filter(|floating| floating.window_size.is_some()).map(|floating| floating.group.id);
        let group = own.ok_or_else(|| DockingError::NotInOwnWindow { id: id.to_string() })?;
        if !self.layout.is_open(id) {
            self.layout.show(id, default_place);
        }
        self.layout.set_window_size(group, None)?;
        self.raise(id);
        if let Some(in_use) = self.in_use_in(group, context) {
            let field = field_in_use(in_use, context);
            self.active = Some(in_use);
            self.request_focus(in_use, context);
            self.carried_field = field;
        }
        context.notify();
        Ok(())
    }

    /// Records the size that the user has given to the window of `group`, which was a panel (DOCK-071).
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::UnknownGroup`] when `group` has no such window any more.
    pub(crate) fn own_window_resized(&mut self, group: GroupId, size: FloatingWindowSize) -> Result<(), DockingError> {
        let is_window = self.layout.floating().iter().any(|floating| floating.group.id == group && floating.window_size.is_some());
        if is_window { self.layout.set_window_size(group, Some(size)) } else { Err(DockingError::UnknownGroup { group: group.0 }) }
    }

    /// Returns an error where floating tool windows are windows of the desktop anyway.
    const fn require_panels(&self) -> Result<(), DockingError> {
        match self.floating_host {
            FloatingHost::MainWindow => Ok(()),
            FloatingHost::OwnWindow => Err(DockingError::NoPanels),
        }
    }

    /// Returns the tool window that the user works in when it is in `group`.
    fn in_use_in(&self, group: GroupId, app: &App) -> Option<ToolWindowId> {
        ToolWindowInUse::current(app).filter(|id| self.layout.group_of(*id).is_some_and(|found| found.id == group))
    }

    /// Puts the floating panel of `id` at `place` of the main window, at least as large as the least size of the theme (DOCK-070). Where the main window has
    /// less room, it is shown moved inward and smaller.
    ///
    /// # Errors
    ///
    /// Returns [`DockingError::InOwnWindow`] when `id` is in a window of the desktop or would be, [`DockingError::NotFloating`] when it does not float, and
    /// [`DockingError::UnknownToolWindow`] when it is in no group.
    pub fn place_floating(&mut self, id: ToolWindowId, place: FloatingBounds, context: &mut Context<'_, Self>) -> Result<(), DockingError> {
        if self.floating_host == FloatingHost::OwnWindow {
            return Err(DockingError::InOwnWindow { id: id.to_string() });
        }
        let group = self.layout.group_of(id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })?.id;
        if !self.layout.is_floating(id) {
            return Err(DockingError::NotFloating { id: id.to_string() });
        }
        if self.is_in_own_window(id) {
            return Err(DockingError::InOwnWindow { id: id.to_string() });
        }
        let metrics = ActiveTheme::of(context).metrics;
        let (least_width, least_height) = (metrics.floating_panel_smallest_width.get(), metrics.slid_out_smallest_size.get());
        self.layout.place_in_main_window(group, FloatingBounds { width: place.width.max(least_width), height: place.height.max(least_height), ..place })?;
        context.notify();
        Ok(())
    }

    /// Puts the floating panel of `group` in front of the others, because the user pressed the mouse on it (DOCK-070). Nothing happens to a window of the
    /// desktop, which does this itself.
    pub(crate) fn bring_panel_to_front(&mut self, group: GroupId, context: &mut Context<'_, Self>) {
        if self.bring_to_front(group) {
            context.notify();
        }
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
        if self.raise(id) {
            context.notify();
        }
        context.emit(DockingEvent::PositionMenuRequested(id));
        Ok(())
    }

    /// Puts every registered tool window back at its default place, as at the first start: open, but for those that float there or are closed at first
    /// (DOCK-036). Only the arrangement in force changes. In that of a feature, the windows that it names are open, too (DOCK-064).
    pub fn reset(&mut self, context: &mut Context<'_, Self>) {
        let mut default = DockLayout::new(self.edge_share);
        for (id, tool_window) in &self.tool_windows {
            add_to_layout(&mut default, *id, tool_window);
        }
        if let Some(arrangement) = self.arrangement() {
            self.open_windows_of(arrangement, &mut default);
            // One of those windows can float, and must not be taken for another window that floats now.
            self.renumber(&mut default);
        } else {
            self.reset_count = self.reset_count.saturating_add(1);
        }
        self.layout = default;
        self.go_on_with_other_layout(context);
    }

    /// Switches to `arrangement`, whose contract [`ToolWindowArrangement`] has. Does nothing when it is in force already.
    pub fn use_arrangement(&mut self, arrangement: ToolWindowArrangement, context: &mut Context<'_, Self>) {
        if self.arrangement().is_some_and(|in_force| in_force.name == arrangement.name) {
            return;
        }
        let next = if let Some(mut kept) = self.arrangements.remove(arrangement.name) {
            self.open_new_windows_of(arrangement, &mut kept);
            kept
        } else {
            let mut copy = self.layout.clone();
            self.open_windows_of(arrangement, &mut copy);
            copy
        };
        let left = self.switch_to(next, context);
        let usual = match self.in_force.take() {
            Some(before) => {
                self.arrangements.insert(before.arrangement.name.to_owned(), left);
                before.usual
            }
            None => left,
        };
        self.in_force = Some(ArrangementInForce { arrangement, usual });
    }

    /// Switches from `arrangement` to the usual one (DOCK-064). Does nothing when `arrangement` is not in force.
    pub fn leave_arrangement(&mut self, arrangement: ToolWindowArrangement, context: &mut Context<'_, Self>) {
        let Some(ArrangementInForce { usual, .. }) = self.in_force.take_if(|in_force| in_force.arrangement.name == arrangement.name) else { return };
        let left = self.switch_to(usual, context);
        self.arrangements.insert(arrangement.name.to_owned(), left);
    }

    /// Gives the groups of `next`, which takes the place of the layout, numbers that no other group has had: a window that both have stays (DOCK-064).
    fn renumber(&self, next: &mut DockLayout) {
        match self.floating_host {
            FloatingHost::OwnWindow => next.renumber_after(&self.layout),
            FloatingHost::MainWindow => next.renumber_beside_panels(&self.layout),
        }
    }

    /// Takes over the arrangements of an earlier run, by name. One that has been used in this run already stays as it is.
    pub(crate) fn adopt_arrangements(&mut self, stored: BTreeMap<String, DockLayout>) {
        let in_force = self.arrangement().map(|arrangement| arrangement.name);
        for (name, layout) in stored {
            if in_force != Some(name.as_str()) {
                self.arrangements.entry(name).or_insert(layout);
            }
        }
    }

    /// Opens the windows in `layout` that `arrangement` names, as far as they are registered.
    fn open_windows_of(&self, arrangement: ToolWindowArrangement, layout: &mut DockLayout) {
        for id in arrangement.opens {
            if let Some(tool_window) = self.tool_windows.get(id) {
                layout.show_behind(*id, tool_window.default_place);
            }
        }
    }

    /// Opens the windows in `layout` that `arrangement` names and `layout` has never known, because they came with a newer Rustide than it. One that the user
    /// has closed stays closed (DOCK-064).
    fn open_new_windows_of(&self, arrangement: ToolWindowArrangement, layout: &mut DockLayout) {
        let new_ids = arrangement.opens.iter().filter(|id| !layout.contains(**id) && !layout.is_absent(**id)).copied().collect::<Vec<_>>();
        for id in new_ids {
            if let Some(tool_window) = self.tool_windows.get(&id) {
                layout.show_behind(id, tool_window.default_place);
            }
        }
    }

    /// Puts the tool windows where they are in `next`, the layout of another arrangement, and returns the layout that they had. The user goes on working in
    /// their tool window if that is open in both, where it comes into view (DOCK-064).
    fn switch_to(&mut self, mut next: DockLayout, context: &mut Context<'_, Self>) -> DockLayout {
        self.renumber(&mut next);
        self.place_registered(&mut next);
        let left = mem::replace(&mut self.layout, next);
        self.switch_count = self.switch_count.saturating_add(1);
        let in_use = ToolWindowInUse::current(context).filter(|id| self.layout.is_open(*id));
        if let Some(id) = in_use {
            self.layout.select(id);
            self.raise(id);
            self.active = Some(id);
            // Where it stays in the same window of the operating system, the focus and the text field in use stay by themselves.
            if floating_group_of(&left, id) != floating_group_of(&self.layout, id) {
                self.request_focus(id, context);
            }
        }
        self.go_on_with_other_layout(context);
        self.slid_out = in_use.filter(|id| self.layout.is_auto_hidden(*id));
        self.opening_behind = self.layout.floating().iter().filter(|_| in_use.is_none()).map(|floating| floating.group.id).collect();
        left
    }

    /// Puts every registered tool window where it is in `stored`, a layout of an earlier run. One that `stored` does not know takes no room away from the
    /// others (DOCK-050), and one that nobody has registered keeps its place in it until somebody does. It is the layout of the usual arrangement, also while
    /// another one is in force.
    pub(crate) fn restore(&mut self, mut stored: DockLayout, context: &mut Context<'_, Self>) {
        self.place_registered(&mut stored);
        if let Some(in_force) = &mut self.in_force {
            in_force.usual = stored;
            return;
        }
        self.layout = stored;
        self.go_on_with_other_layout(context);
    }

    /// Puts every registered tool window at its place in `layout`, which was made in an earlier run or before some of them were registered.
    fn place_registered(&self, layout: &mut DockLayout) {
        layout.set_edge_share(self.edge_share);
        let is_placed = |id: ToolWindowId, tool_window: &RegisteredToolWindow| !tool_window.is_closed_at_first || layout.is_absent(id);
        let placed = self.tool_windows.iter().filter(|(id, tool_window)| is_placed(**id, tool_window));
        let mut waiting: Vec<(ToolWindowId, DefaultPlace)> = placed.map(|(id, tool_window)| (*id, tool_window.default_place)).collect();
        while !waiting.is_empty() {
            let ids: BTreeSet<ToolWindowId> = waiting.iter().map(|(id, _)| *id).collect();
            // A window that belongs beside another one comes after that, unless they belong beside each other.
            let (behind, ready): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|(_, place)| matches!(place, DefaultPlace::TabAfter(id) if ids.contains(id)));
            let (ready, behind) = if ready.is_empty() { (behind, ready) } else { (ready, behind) };
            for (id, place) in ready {
                layout.add_to_restored(id, place);
            }
            waiting = behind;
        }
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

    /// Returns the docking state automation shows: the name of the arrangement in force, if it is that of a feature, the layout, the registered windows, the
    /// active and slid-out ones, the size that the slid-out one was resized to, and what floating ones are in, all and each. A title that not everybody may
    /// read is replaced by the short one, whoever reads, and such a short one by the first.
    pub fn to_json(&self) -> Value {
        json!({
            "arrangement": self.arrangement().map(|arrangement| arrangement.name),
            "layout": self.layout_json(),
            "toolWindows": self.tool_windows.iter().map(|(id, tool_window)| json!({
                "id": id.as_str(),
                "title": tool_window.entry.told_title().as_ref(),
                "tabTitle": tool_window.entry.told_tab_title().as_ref(),
                "isOpen": self.layout.is_open(*id),
            })).collect::<Vec<_>>(),
            "active": self.active.map(ToolWindowId::as_str),
            "slidOut": self.slid_out.map(ToolWindowId::as_str),
            "slidOutSize": self.slid_out_size().map(share_number),
            "floatingIn": self.floating_host.name(),
            "drag": self.drag.as_ref().map(ShownDrag::to_json),
        })
    }

    /// Returns the layout as automation shows it, with what each floating group is in, and the size of the window that was a panel (DOCK-071).
    fn layout_json(&self) -> Value {
        let mut layout = self.layout.to_json();
        for entry in layout.get_mut("floating").and_then(Value::as_array_mut).into_iter().flatten() {
            let number = entry.pointer("/group/id").and_then(Value::as_u64);
            let floating = self.layout.floating().iter().find(|floating| Some(u64::from(floating.group.id.0)) == number);
            let (Some(floating), Some(fields)) = (floating, entry.as_object_mut()) else { continue };
            let size = floating.window_size.filter(|_| self.floating_host == FloatingHost::MainWindow);
            fields.insert("shownIn".to_owned(), json!(self.host_of(floating).name_for_group()));
            fields.insert("windowSize".to_owned(), size.map_or(Value::Null, |size| json!({ "width": size.width, "height": size.height })));
        }
        layout
    }

    /// Asks for the focus to move to the tool window `id`; the user works in it from now on, with or without a window.
    fn request_focus(&mut self, id: ToolWindowId, context: &mut Context<'_, Self>) {
        self.carried_field = None;
        if let Some(group) = self.layout.group_of(id) {
            self.opening_behind.remove(&group.id);
        }
        ToolWindowInUse::enter(context, id);
        TextFieldInUse::leave(context);
        context.emit(DockingEvent::FocusRequested(id));
    }

    /// Puts the panel of `id` in front of the others if it floats inside the main window (DOCK-070). Returns whether that changed anything,
    /// which the caller tells the observers.
    fn raise(&mut self, id: ToolWindowId) -> bool {
        self.layout.group_of(id).map(|group| group.id).is_some_and(|group| self.bring_to_front(group))
    }

    /// Puts `group` in front of the other panels if it is one, open or closed, and returns whether that changed anything.
    fn bring_to_front(&mut self, group: GroupId) -> bool {
        let is_panel = self.layout.floating().iter().any(|floating| floating.group.id == group && self.host_of(floating) == FloatingHost::MainWindow);
        is_panel && self.layout.bring_to_front(group)
    }

    /// Returns the registered tool window `id`, or an error.
    fn registered(&self, id: ToolWindowId) -> Result<&RegisteredToolWindow, DockingError> {
        self.tool_windows.get(&id).ok_or_else(|| DockingError::UnknownToolWindow { id: id.to_string() })
    }
}

/// Returns the text field in use with the tool window `id`, which the user works in.
fn field_in_use(id: ToolWindowId, app: &App) -> Option<(ToolWindowId, FocusHandle)> {
    TextFieldInUse::current(app).map(|field| (id, field.focus_handle(app)))
}

/// Returns the floating group of `layout` that holds `id`, or `None` while it is in the main window.
fn floating_group_of(layout: &DockLayout, id: ToolWindowId) -> Option<GroupId> {
    layout.group_of(id).filter(|_| layout.is_floating(id)).map(|group| group.id)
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
