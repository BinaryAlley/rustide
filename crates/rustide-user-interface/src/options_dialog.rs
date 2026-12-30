//! The [`OptionsDialog`] type: the window in which the user sees and changes the options (specs/options/options-window.md).

use std::{collections::BTreeSet, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Render, Size, Styled as _, Subscription, Window, div, point, prelude::FluentBuilder as _, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme};

use crate::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, MenuChoice, MenuPopup, MenuPopupEvent, ModalDialog,
    RowExpansion, SettingsRegistry, TreeRow, TreeView, TreeViewEvent, corner_grip, dialog_frame, icon, move_focus,
    options_commands::{ACCEPT_OPTIONS, CANCEL_OPTIONS, COLLAPSE_SECTION, EXPAND_SECTION, SEARCH_OPTIONS, SELECT_PAGE, SET_VALUE},
    options_contents::{ShownControl, ShownItem},
    options_list_view::row_arguments,
    options_page_view::OptionsPageView,
    options_registry::OptionsRegistry,
    options_tree::{OptionsNode, OptionsTree},
    options_window::OptionsWindow,
    to_color,
};

/// The title of the window.
const TITLE: &str = "Options";

/// What the entries of an open list are found by, with the number of the entry behind it.
const LIST_ENTRY_NAME: &str = "options-choice";

/// What the search box says while it is empty (OPTIONS-060).
const SEARCH_PLACEHOLDER: &str = "Search Options (Ctrl+E)";

/// The content of the options window. It draws what [`OptionsWindow`] holds and changes it with the commands that work without a window too, so what is on the
/// screen and what automation reads never disagree.
#[derive(Debug)]
pub(crate) struct OptionsDialog {
    /// The tree.
    tree_view: Entity<TreeView>,
    /// The entries in the rows of the tree, from top to bottom.
    row_ids: Vec<&'static str>,
    /// The entry that was selected when the rows were last shown.
    selected: Option<&'static str>,
    /// The page.
    page: OptionsPageView,
    /// The focus of the tree.
    tree_focus: FocusHandle,
    /// The focus of OK.
    accept_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The list of a drop-down box that is open, and the subscription to its events.
    open_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// How often OK had been refused because of wrong input when the window last went to the box with it.
    seen_refusals: usize,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl OptionsDialog {
    /// Opens the window as large as `last_size`, or as large as it is at first (OPTIONS-012, OPTIONS-014).
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now.
    pub(crate) fn open(last_size: Option<Size<Pixels>>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let metrics = ActiveTheme::of(app).metrics;
        let of = |width: LogicalPixels, height: LogicalPixels| size(px(width.get()), px(height.get()));
        let first_size = last_size.unwrap_or_else(|| of(metrics.options_window_width, metrics.options_window_height));
        let smallest = of(metrics.options_window_minimum_width, metrics.options_window_minimum_height);
        ModalDialog::open_resizable(app, TITLE.into(), give_up(), smallest, move |_, _| first_size, Self::new)
    }

    /// Creates the content of `window`, with the focus on the tree (OPTIONS-065).
    fn new(window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let tree_focus = context.focus_handle();
        window.focus(&tree_focus, context);
        let view_focus = tree_focus.clone();
        let tree_view = context.new(|_| TreeView::new().with_names_only().with_focus_handle(view_focus));
        let subscriptions = vec![
            context.subscribe(&tree_view, |this, _, event, context| this.handle_tree_event(*event, context)),
            context.observe_global_in::<OptionsWindow>(window, Self::follow_window),
            context.observe_global::<OptionsRegistry>(Self::sync),
            context.observe_global::<SettingsRegistry>(Self::sync),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
            context.observe_window_bounds(window, |_, window, context| {
                let current_size = window.viewport_size();
                OptionsWindow::remember_size(context, current_size);
            }),
        ];
        let (accept_focus, cancel_focus) = (context.focus_handle(), context.focus_handle());
        let mut dialog = Self {
            tree_view,
            row_ids: Vec::new(),
            selected: None,
            page: OptionsPageView::default(),
            tree_focus,
            accept_focus,
            cancel_focus,
            open_list: None,
            seen_refusals: 0,
            _subscriptions: subscriptions,
        };
        dialog.sync(context);
        dialog
    }

    /// Returns the page, for its scroll bar, which the drag of the thumb changes.
    pub(crate) const fn page(&mut self) -> &mut OptionsPageView {
        &mut self.page
    }

    /// Shows the tree and the page as [`OptionsWindow`] has them now, and scrolls to the selected row when another one is selected (OPTIONS-024).
    fn sync(&mut self, context: &mut Context<'_, Self>) {
        let tree = OptionsTree::of(context);
        let rows = OptionsWindow::rows(context, &tree);
        let selected = OptionsWindow::selected(context, &tree).map(|node| node.id);
        self.row_ids = rows.iter().map(|node| node.id).collect();
        let selected_row = self.row_ids.iter().position(|id| Some(*id) == selected);
        let not_implemented: BTreeSet<usize> = rows.iter().enumerate().filter(|(_, node)| !node.is_implemented).map(|(index, _)| index).collect();
        let tree_rows = rows.iter().map(|node| tree_row(node, context)).collect();
        let is_moved = self.selected != selected;
        self.tree_view.update(context, |view, view_context| {
            view.set_rows(tree_rows, selected_row, view_context);
            view.set_not_implemented_rows(not_implemented, view_context);
            if let Some(row) = selected_row.filter(|_| is_moved) {
                view.scroll_to_row(row);
            }
        });
        self.selected = selected;
        if is_moved {
            self.open_list = None;
        }
        let page = OptionsWindow::page(context, &tree).map(|node| node.id);
        self.page.show(page, &OptionsWindow::shown_items(context), context);
        context.notify();
    }

    /// Shows what [`OptionsWindow`] holds now. When OK was just refused because of wrong input, the focus goes to the box with it, and the page scrolls to
    /// that box (OPTIONS-054).
    fn follow_window(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.sync(context);
        if let Some((count, setting)) = OptionsWindow::refusal(context).filter(|(count, _)| *count != self.seen_refusals) {
            self.seen_refusals = count;
            self.page.focus_number(setting, window, context);
        }
    }

    /// Opens the list of the drop-down box of `setting` below the box, with a check mark before the entry that is chosen (OPTENV-024). Choosing an entry
    /// changes the setting in the window; opening the list changes nothing.
    pub(crate) fn open_list(&mut self, setting: &'static str, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = OptionsWindow::shown_items(context);
        let shown = ShownItem::controls(&items).into_iter().enumerate().find_map(|(index, control)| match control {
            ShownControl::Choice(choice) if choice.is_enabled && choice.declared.setting() == Some(setting) => Some((self.page.bounds_of(index)?, choice)),
            ShownControl::CheckBox(_)
            | ShownControl::Number(_)
            | ShownControl::Choice(_)
            | ShownControl::Button(_)
            | ShownControl::List(_)
            | ShownControl::TextBox(_) => None,
        });
        let Some((bounds, choice)) = shown else { return };
        let entries = choice.choices.iter().map(|entry| MenuChoice {
            label: entry.name.into(),
            is_checked: choice.chosen == Some(*entry),
            command: SET_VALUE,
            arguments: CommandArguments::default().with("setting", setting).with("value", entry.value),
        });
        let entries: Vec<MenuChoice> = entries.collect();
        // The list starts on the lower border of its box, so that the two share that line (THEMEDARK-248).
        let outline = px(ActiveTheme::of(context).metrics.options_control_outline.get());
        let origin = point(bounds.left(), bounds.bottom() - outline);
        let popup = context.new(|popup_context| MenuPopup::with_choices(entries, origin, window, popup_context).of_box(bounds.size.width, LIST_ENTRY_NAME));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((popup, subscription));
        context.notify();
    }

    /// Does what a click in the tree means: it selects the row, or expands or collapses it (OPTIONS-022).
    fn handle_tree_event(&self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        let (index, is_toggled) = match event {
            TreeViewEvent::Selected(index) => (index, false),
            TreeViewEvent::Toggled(index) | TreeViewEvent::Activated(index) => (index, true),
            TreeViewEvent::ContextMenuRequested { .. }
            | TreeViewEvent::ButtonPressed { .. }
            | TreeViewEvent::HeadingClicked(_)
            | TreeViewEvent::CheckClicked(_)
            | TreeViewEvent::SelectionChanged { .. } => return,
        };
        let Some(id) = self.row_ids.get(index).copied() else { return };
        if !is_toggled {
            run(SELECT_PAGE, &CommandArguments::default().with("page", id), context);
        } else if OptionsTree::of(context).find(id).is_some_and(|node| node.has_entries) {
            let command = if OptionsWindow::is_expanded(context, id) { COLLAPSE_SECTION } else { EXPAND_SECTION };
            run(command, &CommandArguments::default().with("section", id), context);
        }
    }

    /// Does what the key of `event` says (OPTIONS-065, OPTIONS-066).
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::Confirm) => self.press_control(true, window, context),
            // A box for a number or a text takes the space as a character, like every other one.
            Some(DialogKey::Press) if self.is_box_focused(window, context) => return,
            Some(DialogKey::Press) => self.press_control(false, window, context),
            Some(DialogKey::GiveUp) => run(CANCEL_OPTIONS, &CommandArguments::default(), context),
            Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                // The search box does nothing yet, so the focus leaves it out.
                let page_controls = self.page.usable_controls(&OptionsWindow::shown_items(context));
                let buttons = [self.accept_focus.clone(), self.cancel_focus.clone()];
                let controls: Vec<FocusHandle> = [self.tree_focus.clone()].into_iter().chain(page_controls).chain(buttons).collect();
                move_focus(&controls, key == DialogKey::NextControl, window, context);
                self.page.scroll_to_focus(window);
            }
            None if self.press_step_key(event, window, context) || self.press_list_key(event, window, context) => {}
            None if event.keystroke.modifiers.modified() || !self.tree_focus.is_focused(window) || !self.press_tree_key(&event.keystroke.key, context) => {
                return;
            }
            None => {}
        }
        context.stop_propagation();
        context.notify();
    }

    /// Takes a step in the number box that has the focus when `event` is Up or Down (OPTIONS-044). Returns `false` when nothing was changed.
    fn press_step_key(&self, event: &KeyDownEvent, window: &Window, context: &mut Context<'_, Self>) -> bool {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() || !["up", "down"].contains(&key) {
            return false;
        }
        let items = OptionsWindow::shown_items(context);
        let Some(ShownControl::Number(number)) = self.page.focused_control(&items, window) else { return false };
        let stepped = number.declared.setting().zip(number.step(key == "up"));
        if let Some((setting, value)) = stepped {
            set(setting, value.to_string(), context);
        }
        stepped.is_some()
    }

    /// Selects another row of the list that has the focus when `event` is Up, Down, Home or End, and moves the selected one with Ctrl+Up and Ctrl+Down
    /// (OPTIONS-046). Returns `false` when the event says nothing to a list.
    fn press_list_key(&self, event: &KeyDownEvent, window: &Window, context: &mut Context<'_, Self>) -> bool {
        let items = OptionsWindow::shown_items(context);
        let Some(ShownControl::List(shown)) = self.page.focused_control(&items, window) else { return false };
        let (key, modifiers) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if modifiers.secondary(context) && modifiers.number_of_modifiers() == 1 {
            let moved = shown.list.reorder.and_then(|(up, down)| match key {
                "up" => Some(up),
                "down" => Some(down),
                _ => None,
            });
            if let Some(command) = moved {
                run(command, &CommandArguments::default(), context);
            }
            return moved.is_some();
        }
        if modifiers.modified() || !["up", "down", "home", "end"].contains(&key) {
            return false;
        }
        if let Some(row) = shown.list.row_for_key(key) {
            run(shown.list.select, &row_arguments(row), context);
        }
        true
    }

    /// Returns whether a box for a number or a text has the focus.
    fn is_box_focused(&self, window: &Window, app: &App) -> bool {
        matches!(self.page.focused_control(&OptionsWindow::shown_items(app), window), Some(ShownControl::Number(_) | ShownControl::TextBox(_)))
    }

    /// Presses the control that has the focus, with Enter when it `is_enter` and with Space otherwise. Enter presses OK unless another button or a link has the
    /// focus, and Space switches a check box and opens a list.
    fn press_control(&mut self, is_enter: bool, window: &mut Window, context: &mut Context<'_, Self>) {
        let no_arguments = CommandArguments::default();
        if self.cancel_focus.is_focused(window) {
            run(CANCEL_OPTIONS, &no_arguments, context);
            return;
        }
        let items = OptionsWindow::shown_items(context);
        match self.page.focused_control(&items, window) {
            Some(ShownControl::Button(button)) => {
                if button.is_enabled && button.is_implemented {
                    run(button.command, &no_arguments, context);
                }
            }
            Some(ShownControl::CheckBox(check_box)) if !is_enter => {
                if let (Some(setting), Some(is_on)) = (check_box.declared.setting(), check_box.value) {
                    switch(setting, !is_on, context);
                }
            }
            Some(ShownControl::Choice(choice)) if !is_enter => {
                if let Some(setting) = choice.declared.setting() {
                    self.open_list(setting, window, context);
                }
            }
            Some(ShownControl::List(shown)) if !is_enter => {
                let row = shown.list.selected_index().and_then(|index| shown.list.rows.get(index));
                if let Some((command, row)) = shown.list.switch.zip(row) {
                    run(command, &row_arguments(row), context);
                }
            }
            Some(ShownControl::CheckBox(_) | ShownControl::Number(_) | ShownControl::Choice(_) | ShownControl::List(_) | ShownControl::TextBox(_)) | None => {
                if is_enter || self.accept_focus.is_focused(window) {
                    run(ACCEPT_OPTIONS, &no_arguments, context);
                }
            }
        }
    }

    /// Does what the key called `key` says to the tree (OPTIONS-066). Returns `false` when it says nothing.
    fn press_tree_key(&self, key: &str, context: &mut Context<'_, Self>) -> bool {
        let tree = OptionsTree::of(context);
        let Some(selected) = OptionsWindow::selected(context, &tree) else { return false };
        let ancestors = tree.ancestors(selected.id);
        // The selected row can be hidden in a collapsed section. Then the keys go on from what it is in.
        let shown = [selected.id].into_iter().chain(ancestors.iter().copied()).find_map(|id| self.row_ids.iter().position(|row| *row == id));
        let Some(row) = shown else { return false };
        let is_expanded = OptionsWindow::is_expanded(context, selected.id);
        let target = match key {
            "up" => row.checked_sub(1).and_then(|previous| self.row_ids.get(previous)),
            "down" => self.row_ids.get(row + 1),
            "home" => self.row_ids.first(),
            "end" => self.row_ids.last(),
            "left" if !(selected.has_entries && is_expanded) => ancestors.first(),
            "left" | "right" => {
                if selected.has_entries && is_expanded == (key == "left") {
                    let command = if is_expanded { COLLAPSE_SECTION } else { EXPAND_SECTION };
                    run(command, &CommandArguments::default().with("section", selected.id), context);
                }
                None
            }
            _ => return false,
        };
        if let Some(id) = target {
            run(SELECT_PAGE, &CommandArguments::default().with("page", *id), context);
        }
        true
    }

    /// Returns the tree with the search box above it.
    fn render_tree(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        div()
            .w(px(metrics.options_tree_width.get()))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(metrics.options_tree_top.get()))
            .child(render_search_box(theme, window, context))
            .child(
                div()
                    .track_focus(&self.tree_focus)
                    .debug_selector(|| "options-tree".to_owned())
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .border_color(to_color(theme.colors.options_tree_border))
                    .child(self.tree_view.clone()),
            )
    }

    /// Returns OK and Cancel, in one row at the right.
    fn render_buttons(&self, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let button = |label: &'static str, command: CommandId, role: DialogButtonRole, focus_handle: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus_handle.clone()).with_minimum_width(metrics.options_button_width)
        };
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(px(metrics.options_button_gap.get()))
            .pt(px(metrics.options_buttons_top.get()))
            .child(button("OK", ACCEPT_OPTIONS, DialogButtonRole::Default, &self.accept_focus))
            .child(button("Cancel", CANCEL_OPTIONS, DialogButtonRole::Plain, &self.cancel_focus))
    }
}

impl Render for OptionsDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let edge = px(metrics.options_window_edge.get());
        let tree = OptionsTree::of(context);
        let page = OptionsWindow::page(context, &tree);
        let items = OptionsWindow::shown_items(context);
        let contents = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .gap(px(metrics.options_page_start.get()))
            .child(self.render_tree(&theme, window, context))
            .child(self.page.render(page, &items, &theme, window, context));
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .px(edge)
            .pt(px(metrics.options_search_top.get()))
            .pb(edge)
            .child(contents)
            .child(self.render_buttons(&theme))
            .child(render_grip(&theme))
            .children(self.open_list.as_ref().map(|(popup, _)| popup.clone()));
        dialog_frame(TITLE.into(), &give_up(), body, window, context).on_key_down(context.listener(Self::press_key))
    }
}

/// Runs `command` with `arguments`, as a click or a key does.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "command run from the options window");
}

/// Switches the check box of `setting` on, or off unless `is_on`.
pub(crate) fn switch(setting: &'static str, is_on: bool, app: &mut App) {
    set(setting, is_on.to_string(), app);
}

/// Gives the control of `setting` the value `value`: what stands in a box for a number, or the value of an entry of a list.
pub(crate) fn set(setting: &'static str, value: String, app: &mut App) {
    run(SET_VALUE, &CommandArguments::default().with("setting", setting).with("value", value), app);
}

/// Returns what closes the window without keeping anything.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CANCEL_OPTIONS, &CommandArguments::default(), app))
}

/// Returns the row of the entry `node`.
fn tree_row(node: &OptionsNode, app: &App) -> TreeRow {
    let expansion = match (node.has_entries, OptionsWindow::is_expanded(app, node.id)) {
        (false, _) => RowExpansion::None,
        (true, false) => RowExpansion::Collapsed,
        (true, true) => RowExpansion::Expanded,
    };
    TreeRow { expansion, is_bold: false, ..TreeRow::new(node.depth, node.name, None) }
}

/// Returns the search box, which shows only its placeholder while searching is not implemented (OPTIONS-060, NOTDONE-004).
fn render_search_box(theme: &Theme, window: &Window, app: &App) -> Div {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let is_implemented = CommandDispatcher::is_implemented(app, SEARCH_OPTIONS);
    let text_color = if is_implemented { colors.text_secondary } else { colors.not_implemented_text };
    let wash = to_color(colors.not_implemented_icon_wash);
    let magnifier = div().relative().flex_none().child(icon("search", window)).when(!is_implemented, |glyph| glyph.child(div().absolute().inset_0().bg(wash)));
    div()
        .debug_selector(|| "options-search-box".to_owned())
        .h(px(metrics.search_box_height.get()))
        .flex_none()
        .flex()
        .items_center()
        .bg(to_color(colors.search_box_fill))
        .border_1()
        .border_color(to_color(colors.search_box_border))
        .pl(px(metrics.search_box_text_inset.get()))
        .pr(px(metrics.search_box_inset.get()))
        .text_color(to_color(text_color))
        .child(div().flex_1().min_w_0().truncate().child(SEARCH_PLACEHOLDER))
        .child(magnifier)
}

/// Returns the grip in the lower right corner, which shows that the window can be resized there: a triangle of dots (OPTIONS-012).
fn render_grip(theme: &Theme) -> AnyElement {
    let grip = corner_grip(false, to_color(theme.colors.grip_dots));
    div().absolute().right_0().bottom_0().size(px(theme.metrics.options_grip_size.get())).child(grip).into_any_element()
}
