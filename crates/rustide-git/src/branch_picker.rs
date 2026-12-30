//! The branch picker: the list that hangs from the branch box of the Git Changes window or opens above the status bar (GITBRANCH-001 to GITBRANCH-011).

use std::{
    fmt::{self, Formatter},
    ops::Range,
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollStrategy, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Subscription, UniformListScrollHandle, WeakEntity, Window, anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px, size,
    transparent_black, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, GroupPlace, ListScrollBar, MainWindowOverlay, MenuPopup, MenuPopupEvent, RegistrationError, Scrolled as _, TextField,
    TextFieldEvent, TextFieldStyle, ToolbarButtonBounds, TooltipView, icon_of_size, is_context_menu_key, move_focus, popup_backdrop,
    register_main_window_overlay, shorten_in_middle, show_row_for_menu, text_width, to_color, to_pixels,
};

use crate::{
    Branch, BranchList, GitService, RepositorySnapshot,
    branch::visible_branches,
    branch_picker_state::{BranchPickerPlace, BranchTab},
    changes_commands::{MANAGE_BRANCHES, NEW_BRANCH, VIEW_FILE_HISTORY},
    changes_model::{shown_in_lines, shown_on_one_line},
    git_commands::{
        CHECKOUT_BRANCH, CLOSE_BRANCH_PICKER, COMPARE_WITH_CURRENT_BRANCH, DELETE_BRANCH, MERGE_BRANCH, PIN_BRANCH, REBASE_ONTO_BRANCH, RENAME_BRANCH,
        SELECT_BRANCH_TAB, SET_BRANCH_FILTER,
    },
};

/// The identifier of the picker as an overlay of the main window (GITBRANCH-001).
const OVERLAY_ID: &str = "git.branch-picker";

/// Where the picker stands among the overlays of the main window.
const OVERLAY_PLACE: GroupPlace = GroupPlace::new(200);

/// How tall the row of the filter box and the buttons above the tabs is (GITBRANCH-002).
const TOP_HEIGHT: f32 = 37.0;

/// The glyph of the "..." button beside New Branch.
const MORE_ICON: &str = "additional-operations";

/// The glyph of the branch glyph and its badges (GITBRANCH-004).
const BRANCH_ICON: &str = "branch";

/// The glyph of a local branch that follows one on the server (GITBAR-004).
const FOLLOWING_ICON: &str = "branch-following";

/// A popup that the picker opened: the "..." menu or the context menu of a row (GITBRANCH-010, GITBRANCH-011).
struct OpenPopup {
    /// The menu.
    popup: Entity<MenuPopup>,
    /// The subscription to its events.
    _subscription: Subscription,
}

/// The view of the branch picker. Its state is in [`GitService`]; this only draws it and turns clicks and keys into commands (GITBRANCH-001).
pub(crate) struct BranchPicker {
    /// The Git service with the picker's state. The picker does not keep a closed service.
    service: WeakEntity<GitService>,
    /// The filter box.
    filter_field: Entity<TextField>,
    /// The focus of the filter box.
    filter_focus: FocusHandle,
    /// The focus of the New Branch button.
    new_branch_focus: FocusHandle,
    /// The focus of the "..." button.
    more_focus: FocusHandle,
    /// The focus of the two tabs.
    tabs_focus: [FocusHandle; 2],
    /// The focus of the list.
    list_focus: FocusHandle,
    /// The row that the keyboard chose, as an index among the rows shown.
    highlighted: Option<usize>,
    /// The row that the keyboard begins at when it goes into the list, which is the current branch (GITBRANCH-009).
    keyboard_start: Option<usize>,
    /// Whether the filter box takes the focus at the next drawing (GITBRANCH-008).
    needs_focus: bool,
    /// Whether the current branch is scrolled into view as soon as the rows are there (GITBRANCH-005).
    needs_current_scroll: bool,
    /// The list's scroll position.
    scroll: UniformListScrollHandle,
    /// The scroll bar of the list (GITBRANCH-007).
    scroll_bar: ListScrollBar,
    /// The popup that is open, if any.
    popup: Option<OpenPopup>,
    /// The branch whose context menu is open, if it is, and whether it is one of a server, because one of this repository can have the same name.
    context_menu_branch: Option<(String, bool)>,
    /// The generation of the branch list that was seen last.
    last_generation: u64,
    /// Whether the picker was open when the service last told of a change.
    last_is_open: bool,
    /// The tab that the service had when it last told of a change.
    last_tab: BranchTab,
    /// Where the picker's panel was drawn last, for the keys that open a menu.
    panel_origin: Point<Pixels>,
    /// How large the picker's panel is.
    panel_size: Size<Pixels>,
    /// The subscriptions to the service and the filter box.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for BranchPicker {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BranchPicker").field("highlighted", &self.highlighted).field("needs_focus", &self.needs_focus).finish_non_exhaustive()
    }
}

/// Registers `picker` as an overlay of the main window (GITBRANCH-001).
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateOverlay`] when another overlay has the same identifier.
pub(crate) fn register_overlay(app: &mut App, picker: &Entity<BranchPicker>) -> Result<(), RegistrationError> {
    let shown = picker.clone();
    let draw = Rc::new(move |_window: &mut Window, overlay_app: &App| -> Option<AnyElement> {
        let shown_picker = shown.read(overlay_app);
        if !shown_picker.is_open(overlay_app) {
            return None;
        }
        Some(shown.clone().into_any_element())
    });
    register_main_window_overlay(app, MainWindowOverlay { id: OVERLAY_ID, place: OVERLAY_PLACE, draw })
}

/// Returns the rows of the context menu of `branch` (GITBRANCH-011). `is_current` says whether it is the current branch and `is_ongoing` whether a merge or
/// the like is in progress.
pub(crate) fn context_menu_items(branch: &Branch, is_current: bool, is_ongoing: bool) -> Vec<MenuItem> {
    let name = branch.name.as_str();
    // A branch of this repository can be called like one of the server, so both are named whole (COMPARE-106, GITBRANCH-073).
    let whole = branch.ref_name();
    let on_branch = |command: CommandId, label: Option<&'static str>, is_available: bool| {
        let is_short = command == COMPARE_WITH_CURRENT_BRANCH && !branch.is_remote;
        let named = if is_short { name } else { whole.as_str() };
        let mut row = MenuCommandRow::new(command).with_argument("branch", named).available_when(is_available);
        if let Some(label) = label {
            row = row.with_label(label);
        }
        MenuItem::CommandRow(row)
    };
    let mut rows = vec![
        on_branch(CHECKOUT_BRANCH, Some("Checkout"), !is_current && !is_ongoing),
        MenuItem::Separator,
        on_branch(MERGE_BRANCH, None, !is_current && !is_ongoing),
        on_branch(REBASE_ONTO_BRANCH, None, !is_current && !is_ongoing),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(VIEW_FILE_HISTORY).with_label("View History...")),
        on_branch(COMPARE_WITH_CURRENT_BRANCH, Some("Compare with Current Branch..."), !is_current),
        MenuItem::Separator,
    ];
    if !branch.is_remote {
        rows.push(on_branch(RENAME_BRANCH, Some("Rename"), !is_ongoing));
    }
    rows.push(on_branch(DELETE_BRANCH, Some("Delete"), !is_current && !is_ongoing));
    rows.push(MenuItem::CommandRow(MenuCommandRow::new(PIN_BRANCH).with_label("Pin to Top")));
    rows
}

/// Returns the name of the branch with `index` in `listing`, and whether it is the current one.
fn branch_at<'a>(listing: &'a BranchList, snapshot: Option<&RepositorySnapshot>, index: usize) -> Option<(&'a Branch, bool)> {
    let branch = listing.branches.get(index)?;
    let is_current = !branch.is_remote && snapshot.and_then(|ready| ready.branch.as_deref()) == Some(branch.name.as_str());
    Some((branch, is_current))
}

impl BranchPicker {
    /// Creates the picker for the service `service`.
    pub(crate) fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let style = text_field_style(context);
        let filter_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let filter_focus = filter_field.read(context).focus_handle(context);
        let subscription = context.observe(service, |this, _, context| this.service_changed(context));
        let field_subscription = context.subscribe(&filter_field, |this, _, event: &TextFieldEvent, context| match event {
            TextFieldEvent::Changed => this.filter_changed(context),
            TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
        });
        Self {
            service: service.downgrade(),
            filter_field,
            filter_focus,
            new_branch_focus: context.focus_handle(),
            more_focus: context.focus_handle(),
            tabs_focus: [context.focus_handle(), context.focus_handle()],
            list_focus: context.focus_handle(),
            highlighted: None,
            keyboard_start: None,
            needs_focus: false,
            needs_current_scroll: false,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            popup: None,
            context_menu_branch: None,
            last_generation: 0,
            last_is_open: false,
            last_tab: BranchTab::Locals,
            panel_origin: Point::default(),
            panel_size: Size::default(),
            _subscriptions: vec![subscription, field_subscription],
        }
    }

    /// Returns whether the picker is open, as the service says (GITBRANCH-001).
    fn is_open(&self, app: &App) -> bool {
        self.service.upgrade().is_some_and(|service| service.read(app).picker.is_open)
    }

    /// Returns the branch whose context menu is open, if one is, and whether it is one of a server (GITBRANCH-011).
    pub(crate) const fn context_menu_branch(&self) -> Option<&(String, bool)> {
        self.context_menu_branch.as_ref()
    }

    /// Follows what the service holds: the picker opening and closing, the filter from commands, the rows of a new list and the tab (GITBRANCH-001,
    /// GITBRANCH-008).
    fn service_changed(&mut self, context: &mut Context<'_, Self>) {
        let Some(service) = self.service.upgrade() else { return };
        let (is_open, tab, filter, generation) = {
            let git = service.read(context);
            (git.picker.is_open, git.picker.tab, git.picker.filter.clone(), git.branches.generation)
        };
        let was_open = self.last_is_open;
        self.last_is_open = is_open;
        if !is_open {
            if was_open || self.popup.is_some() || self.context_menu_branch.is_some() || self.needs_focus {
                self.popup = None;
                self.context_menu_branch = None;
                self.needs_focus = false;
                self.highlighted = None;
                self.keyboard_start = None;
            }
            self.last_tab = tab;
            context.notify();
            return;
        }
        if !was_open {
            self.needs_focus = true;
            self.needs_current_scroll = true;
            self.highlighted = None;
            self.keyboard_start = None;
            self.popup = None;
            self.context_menu_branch = None;
        }
        if self.filter_field.read(context).text() != filter.as_str() {
            self.filter_field.update(context, |field, field_context| field.set_text(&filter, field_context));
        }
        let tab_changed = tab != self.last_tab;
        self.last_tab = tab;
        if tab_changed {
            self.highlighted = None;
            self.keyboard_start = None;
            if tab == BranchTab::Locals {
                self.needs_current_scroll = true;
            }
        }
        if generation != self.last_generation {
            self.last_generation = generation;
            self.highlighted = None;
            self.keyboard_start = None;
            if tab == BranchTab::Locals {
                self.needs_current_scroll = true;
            }
        }
        context.notify();
    }

    /// Puts what was typed in the filter box into the service (GITBRANCH-008).
    fn filter_changed(&mut self, context: &mut Context<'_, Self>) {
        let Some(service) = self.service.upgrade() else { return };
        let text = self.filter_field.read(context).text().to_owned();
        if service.read(context).picker.filter == text {
            return;
        }
        let arguments = CommandArguments::default().with("text", text);
        let outcome = CommandDispatcher::run(SET_BRANCH_FILTER, &arguments, context);
        tracing::debug!(?outcome, "branch filter typed");
    }

    /// Returns the positions in the branch list of the rows of `tab` that match `filter`.
    fn matches(listing: Option<&BranchList>, tab: BranchTab, filter: &str) -> Vec<usize> {
        let Some(listing) = listing else { return Vec::new() };
        visible_branches(&listing.branches, tab == BranchTab::Remotes, filter)
    }

    /// Opens the context menu of the branch with `index` in the listing at `origin` (GITBRANCH-011).
    fn open_context_menu(&mut self, branch_index: usize, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(service) = self.service.upgrade() else { return };
        let (items, menu_branch) = {
            let git = service.read(context);
            let snapshot = git.state().snapshot();
            let Some(listing) = git.branches.listing() else { return };
            let Some((branch, is_current)) = branch_at(listing, snapshot, branch_index) else { return };
            let is_ongoing = snapshot.is_some_and(|ready| ready.ongoing_operation.is_some());
            (context_menu_items(branch, is_current, is_ongoing), (branch.name.clone(), branch.is_remote))
        };
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| {
            if matches!(event, MenuPopupEvent::Dismissed) {
                this.popup = None;
                this.context_menu_branch = None;
                context.notify();
            }
        });
        self.context_menu_branch = Some(menu_branch);
        self.popup = Some(OpenPopup { popup, _subscription: subscription });
        context.notify();
    }

    /// Opens the menu of the "..." button at `origin` (GITBRANCH-010).
    fn open_more_menu(&mut self, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = vec![MenuItem::Command(MANAGE_BRANCHES)];
        let popup = context.new(|popup_context| MenuPopup::new(items, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| {
            if matches!(event, MenuPopupEvent::Dismissed) {
                this.popup = None;
                context.notify();
            }
        });
        self.popup = Some(OpenPopup { popup, _subscription: subscription });
        context.notify();
    }

    /// Runs `command` with the branch `name` (GITBRANCH-020, GITBRANCH-050, GITBRANCH-052).
    fn run_branch_command(command: CommandId, name: &str, context: &mut Context<'_, Self>) {
        let arguments = CommandArguments::default().with("branch", name);
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(%command, ?outcome, "branch picker command");
    }

    /// Handles the keys of `event` (GITBRANCH-009): Down from the filter box goes into the list, Up and Down move, Enter checks out, Ctrl+Tab changes the tab,
    /// Tab leads through the controls, Shift+F10 and the menu key open the row's menu and Esc closes the picker.
    #[expect(clippy::too_many_lines, reason = "the keys of the picker are handled together, in the order of GITBRANCH-009")]
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control && key == "tab" {
            let Some(service) = self.service.upgrade() else { return };
            let next = service.read(context).picker.tab.other();
            let arguments = CommandArguments::default().with("tab", next.name());
            let outcome = CommandDispatcher::run(SELECT_BRANCH_TAB, &arguments, context);
            tracing::debug!(?outcome, "branch picker tab key");
            context.stop_propagation();
            return;
        }
        if is_context_menu_key(&event.keystroke) {
            self.open_menu_for_keyboard(window, context);
            context.stop_propagation();
            return;
        }
        if key == "tab" {
            let controls = [
                self.filter_focus.clone(),
                self.new_branch_focus.clone(),
                self.more_focus.clone(),
                self.tabs_focus[0].clone(),
                self.tabs_focus[1].clone(),
                self.list_focus.clone(),
            ];
            move_focus(&controls, !modifiers.shift, window, context);
            context.stop_propagation();
            return;
        }
        if key == "escape" && !event.is_held {
            let outcome = CommandDispatcher::run(CLOSE_BRANCH_PICKER, &CommandArguments::default(), context);
            tracing::debug!(?outcome, "branch picker closed by Esc");
            context.stop_propagation();
            return;
        }
        if (key == "enter" || key == "space") && !modifiers.modified() && !event.is_held {
            if self.new_branch_focus.is_focused(window) {
                if self.can_new_branch(context) {
                    let outcome = CommandDispatcher::run(NEW_BRANCH, &CommandArguments::default(), context);
                    tracing::debug!(?outcome, "New Branch pressed by key in the picker");
                }
                context.stop_propagation();
                return;
            }
            if self.more_focus.is_focused(window) {
                let origin = point(self.panel_origin.x + self.panel_size.width - px(60.0), self.panel_origin.y + px(TOP_HEIGHT));
                self.open_more_menu(origin, window, context);
                context.stop_propagation();
                return;
            }
            for (index, tab) in [BranchTab::Locals, BranchTab::Remotes].into_iter().enumerate() {
                if self.tabs_focus.get(index).is_some_and(|focus| focus.is_focused(window)) {
                    let arguments = CommandArguments::default().with("tab", tab.name());
                    let outcome = CommandDispatcher::run(SELECT_BRANCH_TAB, &arguments, context);
                    tracing::debug!(?outcome, "branch picker tab chosen by key");
                    context.stop_propagation();
                    return;
                }
            }
        }
        let visible = self.visible_rows(context);
        if visible.is_empty() {
            return;
        }
        let current = self.keyboard_start.filter(|index| *index < visible.len());
        match key {
            "down" if !modifiers.modified() => {
                let next = match self.highlighted {
                    Some(index) => (index + 1).min(visible.len().saturating_sub(1)),
                    None => current.unwrap_or(0),
                };
                self.highlighted = Some(next);
                self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                window.focus(&self.list_focus, context);
                context.stop_propagation();
                context.notify();
            }
            "up" if !modifiers.modified() => {
                let next = match self.highlighted {
                    Some(index) => index.saturating_sub(1),
                    None => current.unwrap_or_else(|| visible.len().saturating_sub(1)),
                };
                self.highlighted = Some(next);
                self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                window.focus(&self.list_focus, context);
                context.stop_propagation();
                context.notify();
            }
            "enter" if !modifiers.modified() && !event.is_held => {
                let chosen = self.highlighted.or(current);
                let Some(chosen) = chosen else { return };
                let Some(name) = self.branch_name_of_visible(chosen, context) else { return };
                Self::run_branch_command(CHECKOUT_BRANCH, &name, context);
                context.stop_propagation();
            }
            _ => {}
        }
    }

    /// Opens the context menu for the highlighted row from the keyboard (GITBRANCH-009).
    fn open_menu_for_keyboard(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let visible = self.visible_rows(context);
        if visible.is_empty() {
            return;
        }
        let row = self.highlighted.or(self.keyboard_start).unwrap_or(0).min(visible.len().saturating_sub(1));
        let Some(branch_index) = visible.get(row).copied() else { return };
        self.open_context_menu(branch_index, self.menu_origin(row, context), window, context);
    }

    /// Scrolls the row at `visible_index` of the visible rows into view, and returns where its context menu opens: under it (GITBRANCH-011).
    fn menu_origin(&self, visible_index: usize, app: &App) -> Point<Pixels> {
        let metrics = &ActiveTheme::of(app).metrics;
        let left = self.panel_origin.x + to_pixels(metrics.git_branch_picker_row_highlight_left) + px(4.0);
        point(left, show_row_for_menu(&self.scroll, visible_index, to_pixels(metrics.git_branch_picker_row_height)).y)
    }

    /// Returns whether the New Branch button can be pressed: there is a commit and no merge or the like is in progress.
    fn can_new_branch(&self, context: &App) -> bool {
        let Some(service) = self.service.upgrade() else { return false };
        let git = service.read(context);
        git.state().snapshot().is_some_and(|snapshot| snapshot.commit.is_some() && snapshot.ongoing_operation.is_none())
    }

    /// Returns the indices in the branch list of the rows shown now, as `context` says.
    fn visible_rows(&self, context: &App) -> Vec<usize> {
        let Some(service) = self.service.upgrade() else { return Vec::new() };
        let git = service.read(context);
        Self::matches(git.branches.listing(), git.picker.tab, &git.picker.filter)
    }

    /// Returns the whole name of the branch at row `visible_index` of the visible rows (GITBRANCH-073).
    fn branch_name_of_visible(&self, visible_index: usize, context: &App) -> Option<String> {
        let service = self.service.upgrade()?;
        let git = service.read(context);
        let visible = Self::matches(git.branches.listing(), git.picker.tab, &git.picker.filter);
        let branch_index = *visible.get(visible_index)?;
        git.branches.listing()?.branches.get(branch_index).map(Branch::ref_name)
    }

    /// Returns the list column and the two tabs as the state says, and the rows' indices.
    fn summary(&self, context: &App) -> PickerSummary {
        let Some(service) = self.service.upgrade() else { return PickerSummary::default() };
        let git = service.read(context);
        let listing = git.branches.listing();
        let snapshot = git.state().snapshot();
        let visible = Self::matches(listing, git.picker.tab, &git.picker.filter);
        let has_remote = listing.is_some_and(BranchList::has_remote_branches);
        let is_reading = git.branches.is_reading;
        let is_unborn_without_commit = snapshot.is_some_and(|ready| ready.commit.is_none());
        let is_ongoing = snapshot.is_some_and(|ready| ready.ongoing_operation.is_some());
        let can_new_branch = snapshot.is_some() && !is_unborn_without_commit && !is_ongoing;
        let current = snapshot.and_then(|ready| ready.branch.as_deref()).map(str::to_owned);
        let tab = git.picker.tab;
        let filter = git.picker.filter.clone();
        let place = git.picker.place;
        PickerSummary { visible, has_remote, is_reading, can_new_branch, current, tab, filter, place }
    }
}

/// What one drawing of the picker reads from the service.
struct PickerSummary {
    /// The indices in the branch list of the rows shown.
    visible: Vec<usize>,
    /// Whether there is a branch on a server at all.
    has_remote: bool,
    /// Whether the branches are being read.
    is_reading: bool,
    /// Whether New Branch can be pressed.
    can_new_branch: bool,
    /// The name of the current branch.
    current: Option<String>,
    /// The tab shown.
    tab: BranchTab,
    /// The text of the filter box.
    filter: String,
    /// Where the picker opened.
    place: BranchPickerPlace,
}

impl Default for PickerSummary {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            has_remote: false,
            is_reading: false,
            can_new_branch: false,
            current: None,
            tab: BranchTab::Locals,
            filter: String::new(),
            place: BranchPickerPlace::StatusBar,
        }
    }
}

impl PickerSummary {
    /// Returns the empty text of the list, if it shows one instead of rows (GITBRANCH-008).
    fn empty_text(&self) -> Option<&'static str> {
        if !self.visible.is_empty() {
            return None;
        }
        if self.tab == BranchTab::Remotes && !self.has_remote {
            Some("This repository has no server.")
        } else if self.is_reading && self.filter.is_empty() {
            None
        } else {
            Some("No branch has this name.")
        }
    }
}

/// Returns how the filter box of the picker draws its caret and selection.
fn text_field_style(app: &App) -> TextFieldStyle {
    let theme = ActiveTheme::of(app);
    TextFieldStyle {
        caret: to_color(theme.colors.search_box_caret),
        caret_width: to_pixels(theme.metrics.editor_caret_width),
        selection: to_color(theme.colors.search_box_selection_fill),
    }
}

/// Returns an element that records the bounds it is drawn at in `bounds`.
fn record_bounds(bounds: ToolbarButtonBounds) -> AnyElement {
    let cell = bounds;
    canvas(move |drawn, _, _| cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full().into_any_element()
}

impl Render for BranchPicker {
    #[expect(clippy::too_many_lines, reason = "the picker's panel is one layout of its filter, tabs, buttons and list, which reads best in order")]
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let summary = self.summary(context);
        let width = match summary.place {
            BranchPickerPlace::BranchBox => metrics.git_branch_picker_width,
            BranchPickerPlace::StatusBar => metrics.git_branch_picker_status_width,
        };
        let height = match summary.place {
            BranchPickerPlace::BranchBox => metrics.git_branch_picker_height,
            BranchPickerPlace::StatusBar => metrics.git_branch_picker_status_height,
        };
        let panel_size = size(to_pixels(width), to_pixels(height));
        let viewport = window.viewport_size();
        let origin = match summary.place {
            BranchPickerPlace::StatusBar => {
                let x = px((f32::from(viewport.width) - f32::from(panel_size.width)).max(0.0));
                let y = px((f32::from(viewport.height) - f32::from(to_pixels(metrics.status_bar_height)) - f32::from(panel_size.height)).max(0.0));
                point(x, y)
            }
            BranchPickerPlace::BranchBox => {
                let bounds = self.service.upgrade().and_then(|service| service.read(context).branch_box_bounds.get());
                let border = to_pixels(metrics.git_changes_border);
                if let Some(bounds) = bounds {
                    let x = (bounds.left() - border).clamp(px(0.0), (viewport.width - panel_size.width).max(px(0.0)));
                    let y = (bounds.bottom() + border).max(px(0.0));
                    point(x, y)
                } else {
                    let x = px((f32::from(viewport.width) - f32::from(panel_size.width)).max(0.0));
                    let y = px((f32::from(viewport.height) - f32::from(to_pixels(metrics.status_bar_height)) - f32::from(panel_size.height)).max(0.0));
                    point(x, y)
                }
            }
        };
        self.panel_origin = origin;
        self.panel_size = panel_size;
        let tabs_height = f32::from(to_pixels(metrics.git_branch_picker_tabs_height));
        let line_height = f32::from(to_pixels(metrics.git_branch_picker_list_line_height));
        let list_top = TOP_HEIGHT + tabs_height + line_height;
        let inner_width = f32::from(panel_size.width) - 2.0;
        let list_height = (f32::from(panel_size.height) - 2.0 - list_top).max(24.0);
        if summary.tab == BranchTab::Locals
            && self.needs_current_scroll
            && let Some(current) = &summary.current
        {
            self.needs_current_scroll = false;
            if let Some(index) = current_row(context, &self.service, &summary.visible, current) {
                self.scroll.scroll_to_item(index, ScrollStrategy::Center);
            }
        }
        if self.keyboard_start.is_none() && summary.tab == BranchTab::Locals {
            self.keyboard_start = summary.current.as_deref().and_then(|current| current_row(context, &self.service, &summary.visible, current));
        }
        if let Some(highlighted) = self.highlighted
            && highlighted >= summary.visible.len()
        {
            self.highlighted = None;
        }
        if self.needs_focus {
            self.needs_focus = false;
            let focus = self.filter_focus.clone();
            context.defer_in(window, move |_, focus_window, focus_context| focus_window.focus(&focus, focus_context));
        }
        let backdrop = {
            let picker = context.weak_entity();
            popup_backdrop(window, move |_, _, backdrop_app| {
                if picker.update(backdrop_app, Self::dismissed_by_backdrop).is_err() {
                    tracing::debug!("the branch picker closed before its backdrop was pressed");
                }
            })
        };
        let theme_colors = &theme.colors;
        let new_branch_focus = self.new_branch_focus.clone();
        let new_branch_click = context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
            let outcome = CommandDispatcher::run(NEW_BRANCH, &CommandArguments::default(), context);
            tracing::debug!(?outcome, "New Branch pressed in the picker");
        });
        let more_bounds = ToolbarButtonBounds::default();
        let more_click_bounds = Rc::clone(&more_bounds);
        let more_focus = self.more_focus.clone();
        let more_click = context.listener(move |this: &mut Self, _: &ClickEvent, menu_window: &mut Window, context: &mut Context<'_, Self>| {
            let menu_origin = more_click_bounds.get().map_or(this.panel_origin, |bounds| point(bounds.left(), bounds.bottom()));
            this.open_more_menu(menu_origin, menu_window, context);
        });
        let filter_focus = self.filter_focus.clone();
        let filter_box = div()
            .id("git-branch-picker-filter")
            .debug_selector(|| "git-branch-picker-filter".to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .h(to_pixels(metrics.git_branch_picker_filter_height))
            .bg(to_color(theme_colors.git_box_fill))
            .border_1()
            .border_color(to_color(theme_colors.git_box_border))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |_: &mut Self, _: &MouseDownEvent, click_window: &mut Window, context: &mut Context<'_, Self>| {
                    click_window.focus(&filter_focus, context);
                }),
            )
            .when(summary.filter.is_empty(), |area| {
                area.child(
                    div()
                        .debug_selector(|| "git-branch-picker-filter-placeholder".to_owned())
                        .absolute()
                        .left(to_pixels(metrics.git_branch_picker_filter_text_inset))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .text_color(to_color(theme_colors.git_box_placeholder))
                        .child("Filter branches"),
                )
            })
            .child(
                div()
                    .size_full()
                    .pl(to_pixels(metrics.git_branch_picker_filter_text_inset))
                    .pr(to_pixels(metrics.git_branch_picker_filter_text_inset))
                    .text_color(to_color(theme_colors.git_box_text))
                    .child(self.filter_field.clone()),
            );
        let (new_fill, new_border, new_text) = if summary.can_new_branch {
            (theme_colors.git_button_fill, theme_colors.git_button_border, theme_colors.git_button_text)
        } else {
            (theme_colors.git_button_disabled_fill, theme_colors.git_button_disabled_border, theme_colors.text_disabled)
        };
        let new_branch = div()
            .id("git-branch-picker-new-branch")
            .debug_selector(|| "git-branch-picker-new-branch".to_owned())
            .flex_none()
            .w(to_pixels(metrics.git_branch_picker_new_branch_width))
            .h(to_pixels(metrics.git_branch_picker_new_branch_height))
            .flex()
            .items_center()
            .justify_center()
            .bg(to_color(new_fill))
            .border_1()
            .border_color(to_color(new_border))
            .text_color(to_color(new_text))
            .track_focus(&new_branch_focus)
            .when(summary.can_new_branch, |button| button.on_click(new_branch_click))
            .child("New Branch");
        let more = div()
            .id("git-branch-picker-more")
            .debug_selector(|| "git-branch-picker-more".to_owned())
            .relative()
            .flex_none()
            .w(to_pixels(metrics.git_branch_picker_more_width))
            .h(to_pixels(metrics.git_branch_picker_new_branch_height))
            .flex()
            .items_center()
            .justify_center()
            .track_focus(&more_focus)
            .on_click(more_click)
            .child(icon_of_size(MORE_ICON, metrics.icon_size, window))
            .child(record_bounds(more_bounds));
        let top_row = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(metrics.git_branch_picker_filter_button_gap))
            .h(px(TOP_HEIGHT))
            .pl(to_pixels(metrics.git_branch_picker_side_inset))
            .pr(to_pixels(metrics.git_branch_picker_right_inset))
            .child(filter_box)
            .child(new_branch)
            .child(more);

        let tabs = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_end()
            .h(px(tabs_height))
            .pl(to_pixels(metrics.git_branch_picker_tabs_left))
            .child(self.render_tab(BranchTab::Locals, summary.tab, &theme, context))
            .child(self.render_tab(BranchTab::Remotes, summary.tab, &theme, context));
        let divider =
            div().flex_none().w_full().h(to_pixels(metrics.git_branch_picker_list_line_height)).bg(to_color(theme_colors.git_branch_picker_list_line));

        let has_scroll_bar = self.scroll_bar.is_needed(&self.scroll.0.borrow().base_handle);
        let scroll_bar_selector: SharedString = "git-branch-picker-scroll-bar".into();
        let rows_scroll = self.scroll.0.borrow().base_handle.with_rows_of(to_pixels(metrics.git_branch_picker_row_height));
        let scroll_bar =
            has_scroll_bar.then(|| self.scroll_bar.render(&rows_scroll, scroll_bar_selector, |view: &mut Self| &mut view.scroll_bar, &theme, context));
        let in_step = self.scroll_bar.keep_in_step(&self.scroll.0.borrow().base_handle, has_scroll_bar, context);
        let right_inset = if has_scroll_bar { ListScrollBar::WIDTH } else { 0.0 };
        let rows = Rc::new(summary.visible.clone());
        let list = uniform_list(
            "git-branch-picker-rows",
            rows.len(),
            context
                .processor(move |this, range: Range<usize>, list_window, list_context| this.render_rows(range, &rows, inner_width, list_window, list_context)),
        )
        .track_scroll(&self.scroll)
        .h(px(list_height));
        let list_area = div().relative().flex_1().min_h_0().w_full().pr(px(right_inset)).track_focus(&self.list_focus).child(list);
        let empty = summary.empty_text().map(|text| {
            div()
                .debug_selector(|| "git-branch-picker-empty".to_owned())
                .absolute()
                .top(px(8.0))
                .left(to_pixels(metrics.git_branch_picker_empty_inset))
                .text_color(to_color(theme_colors.text_dim))
                .child(text)
        });
        let list_with_empty = div().relative().flex_1().min_h_0().w_full().child(list_area).children(empty).children(scroll_bar).child(in_step);
        let panel = div()
            .id("git-branch-picker-panel")
            .debug_selector(|| "git-branch-picker-panel".to_owned())
            .relative()
            .flex()
            .flex_col()
            .w(panel_size.width)
            .h(panel_size.height)
            .bg(to_color(theme_colors.git_branch_picker_fill))
            .border_1()
            .border_color(to_color(theme_colors.git_branch_picker_border))
            .text_color(to_color(theme_colors.git_branch_picker_branch_text))
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .capture_key_down(context.listener(Self::press_key))
            .child(top_row)
            .child(tabs)
            .child(divider)
            .child(list_with_empty);
        div()
            .id("git-branch-picker")
            .child(backdrop)
            .child(deferred(anchored().position(origin).child(panel)).with_priority(2))
            .children(self.popup.as_ref().map(|popup| popup.popup.clone()))
    }
}

/// Returns the row among `visible` that is the local branch `current`, if it is shown.
fn current_row(context: &App, service: &WeakEntity<GitService>, visible: &[usize], current: &str) -> Option<usize> {
    let service = service.upgrade()?;
    let git = service.read(context);
    let listing = git.branches.listing()?;
    visible.iter().position(|&branch_index| listing.branches.get(branch_index).is_some_and(|branch| !branch.is_remote && branch.name == current))
}

impl BranchPicker {
    /// Closes the popup or the picker when the backdrop was pressed (GITBRANCH-001).
    fn dismissed_by_backdrop(&mut self, context: &mut Context<'_, Self>) {
        if self.popup.is_some() {
            self.popup = None;
            self.context_menu_branch = None;
            context.notify();
            return;
        }
        let outcome = CommandDispatcher::run(CLOSE_BRANCH_PICKER, &CommandArguments::default(), context);
        tracing::debug!(?outcome, "branch picker closed by a click outside");
    }

    /// Returns the tab `tab` as the header draws it (GITBRANCH-002).
    fn render_tab(&self, tab: BranchTab, shown: BranchTab, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let name = match tab {
            BranchTab::Locals => "Locals",
            BranchTab::Remotes => "Remotes",
        };
        let selector = match tab {
            BranchTab::Locals => "git-branch-picker-tab-locals",
            BranchTab::Remotes => "git-branch-picker-tab-remotes",
        };
        let focus = self.tabs_focus.get(usize::from(tab == BranchTab::Remotes)).cloned().unwrap_or_else(|| self.filter_focus.clone());
        let is_selected = tab == shown;
        let underline = is_selected.then(|| {
            div()
                .debug_selector(|| "git-branch-picker-tab-underline".to_owned())
                .absolute()
                .left(px(-1.0))
                .right(px(-1.0))
                .bottom_0()
                .h(to_pixels(metrics.git_branch_picker_tab_line_height))
                .bg(to_color(colors.git_branch_picker_tab_line))
        });
        let arguments = CommandArguments::default().with("tab", tab.name());
        div()
            .id(ElementId::Name(selector.into()))
            .debug_selector(move || selector.to_owned())
            .relative()
            .flex()
            .items_center()
            .h_full()
            .when(tab == BranchTab::Locals, |element| element.w(px(49.0)))
            .track_focus(&focus)
            .font_weight(FontWeight::BOLD)
            .text_color(to_color(colors.git_branch_picker_tab_text))
            .hover(move |style| style.text_color(to_color(colors.git_branch_picker_tab_hover_text)))
            .on_click(context.listener(move |_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(SELECT_BRANCH_TAB, &arguments, context);
                tracing::debug!(?outcome, "branch picker tab clicked");
            }))
            .child(div().relative().child(name).children(underline))
            .into_any_element()
    }

    /// Draws the visible rows of `range`.
    fn render_rows(
        &mut self,
        range: Range<usize>,
        visible: &[usize],
        inner_width: f32,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let Some(service) = self.service.upgrade() else { return Vec::new() };
        let theme = ActiveTheme::of(context);
        let metrics = theme.metrics.clone();
        let colors = theme.colors.clone();
        let width = px(inner_width);
        let mut elements = Vec::with_capacity(range.len());
        for index in range {
            let Some(&branch_index) = visible.get(index) else { continue };
            let (branch, is_current) = {
                let git = service.read(context);
                let Some(listing) = git.branches.listing() else { continue };
                let Some((branch, is_current)) = branch_at(listing, git.state().snapshot(), branch_index) else { continue };
                (branch.clone(), is_current)
            };
            let is_highlighted = self.highlighted == Some(index);
            elements.push(render_row(index, branch_index, &branch, is_current, is_highlighted, width, &theme, &metrics, &colors, window, context));
        }
        elements
    }
}

/// Draws one row of the picker (GITBRANCH-004 to GITBRANCH-007).
#[expect(clippy::too_many_arguments, reason = "drawing one row needs its place, its branch, its state and the theme around it")]
#[expect(clippy::too_many_lines, reason = "one row is drawn in one place, from its badge to its click and menu")]
fn render_row(
    visible_index: usize,
    branch_index: usize,
    branch: &Branch,
    is_current: bool,
    is_highlighted: bool,
    width: Pixels,
    theme: &Theme,
    metrics: &rustide_theme::ThemeMetrics,
    colors: &rustide_theme::ThemeColors,
    window: &Window,
    context: &mut Context<'_, BranchPicker>,
) -> AnyElement {
    let row_height = to_pixels(metrics.git_branch_picker_row_height);
    let icon_size = metrics.icon_size;
    let glyph_left = f32::from(to_pixels(metrics.git_branch_picker_row_glyph_left));
    let highlight_left = f32::from(to_pixels(metrics.git_branch_picker_row_highlight_left));
    let highlight_right = f32::from(to_pixels(metrics.git_branch_picker_row_highlight_right));
    let glyph_gap = f32::from(to_pixels(metrics.git_branch_picker_row_glyph_gap));
    let text_right = f32::from(to_pixels(metrics.git_branch_picker_row_text_right_inset));
    let room = (f32::from(width) - glyph_left - f32::from(to_pixels(icon_size)) - glyph_gap - text_right).max(0.0);
    let name = shorten_in_middle(&shown_on_one_line(&branch.name), room, |text| f32::from(text_width(window, theme, text)));
    let glyph = if branch.is_remote {
        let badge_size = to_pixels(metrics.git_branch_picker_badge_size);
        let mark = to_pixels(metrics.git_branch_picker_badge_mark);
        let badge = div()
            .debug_selector(|| "git-branch-picker-remote-badge".to_owned())
            .absolute()
            .right(px(-1.0))
            .bottom(px(-1.0))
            .size(badge_size)
            .rounded_full()
            .bg(to_color(colors.git_branch_badge_remote))
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(mark).h(px(f32::from(badge_size) * 0.55)).bg(to_color(colors.git_branch_picker_fill)))
            .child(div().absolute().h(mark).w(px(f32::from(badge_size) * 0.55)).bg(to_color(colors.git_branch_picker_fill)));
        div().relative().flex_none().size(to_pixels(icon_size)).child(icon_of_size(BRANCH_ICON, icon_size, window)).child(badge)
    } else if branch.follows.is_some() {
        div().flex_none().size(to_pixels(icon_size)).child(icon_of_size(FOLLOWING_ICON, icon_size, window))
    } else {
        div().flex_none().size(to_pixels(icon_size)).child(icon_of_size(BRANCH_ICON, icon_size, window))
    };
    let fill = to_color(colors.git_branch_picker_row_fill);
    let border = to_color(colors.git_branch_picker_row_border);
    let (base_fill, base_border) = if is_highlighted { (fill, border) } else { (transparent_black(), transparent_black()) };
    let tooltip = shown_in_lines(&branch.tooltip());
    let name_for_click = branch.ref_name();
    let inner_pad = (glyph_left - highlight_left - 1.0).max(0.0);
    div()
        .id(ElementId::NamedInteger("git-branch-picker-row".into(), u64::try_from(visible_index).unwrap_or(u64::MAX)))
        .relative()
        .flex_none()
        .w_full()
        .h(row_height)
        .pl(px((highlight_left - 1.0).max(0.0)))
        .pr(px((highlight_right - 1.0).max(0.0)))
        .child(
            div()
                .debug_selector(move || format!("git-branch-picker-row-{visible_index}"))
                .size_full()
                .flex()
                .flex_row()
                .items_center()
                .bg(base_fill)
                .border_1()
                .border_color(base_border)
                .pl(px(inner_pad))
                .gap(to_pixels(metrics.git_branch_picker_row_glyph_gap))
                .hover(move |style| style.bg(fill).border_color(border))
                .child(glyph)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(to_color(colors.git_branch_picker_branch_text))
                        .when(is_current, |text| text.font_weight(FontWeight::BOLD))
                        .child(name),
                ),
        )
        .tooltip(TooltipView::builder(tooltip))
        .on_click(context.listener(move |_: &mut BranchPicker, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, BranchPicker>| {
            BranchPicker::run_branch_command(CHECKOUT_BRANCH, &name_for_click, click_context);
        }))
        .on_mouse_down(
            MouseButton::Right,
            context.listener(move |this: &mut BranchPicker, _: &MouseDownEvent, menu_window: &mut Window, menu_context: &mut Context<'_, BranchPicker>| {
                menu_context.stop_propagation();
                let origin = this.menu_origin(visible_index, menu_context);
                this.open_context_menu(branch_index, origin, menu_window, menu_context);
            }),
        )
        .into_any_element()
}
