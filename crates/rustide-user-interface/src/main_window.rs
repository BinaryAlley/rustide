//! The [`MainWindow`] type: the frame around everything (MAINWIN-001 to MAINWIN-036).

use std::mem;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, NavigationDirection,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, px, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CHOOSE_FROM_NAVIGATION_HISTORY, CLOSE_NAVIGATION_HISTORY_LIST, CLOSE_NEW_PROJECT_LIST, CLOSE_REDO_LIST, CLOSE_UNDO_LIST, CommandDispatcher,
    DockArea, DockingService, DocumentWell, DotGripOrientation, MenuChoice, MenuPopup, MenuStrip, NAVIGATE_BACKWARD, NAVIGATE_FORWARD, NAVIGATION_HISTORY_LIST,
    NEW_PROJECT_LIST, NavigationService, REDO_LIST, RunCommandAction, SolutionService, StatusBarSide, StatusMessage, ToolbarItem, UNDO_LIST, UndoDirection,
    dot_grip, icon, menu_group::menus_with_groups, new_project_commands::NewProjectList, save_prompt_dialog::SavePromptDialog, save_service::SaveService,
    shell_commands::EXIT, status_bar_group::status_bar_items, text_field_in_use::TextFieldInUse, to_color, tool_window_in_use::ToolWindowInUse,
    toolbar_group::toolbar_with_groups, toolbar_list::ToolbarList, toolbar_separator, undo_list_popup::UndoListPopup, undo_service::UndoService,
};

/// The window title when no solution is open.
const PRODUCT_NAME: &str = "Rustide";

/// The space between the "Help" menu and the separator after it.
const SEPARATOR_GAP: f32 = 16.0;

/// The space between the separator and the Search button.
const SEARCH_GAP: f32 = 15.0;

/// The space between the Search button and the solution name badge.
const BADGE_GAP: f32 = 22.0;

/// Runs `command` without arguments, as a click or a key does.
fn run_command(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "command run from the main window");
}

/// Where the window of the save prompt is in its life.
#[derive(Debug)]
enum SavePromptWindow {
    /// No save prompt window is open.
    Closed,
    /// The window is being opened.
    Opening,
    /// The window is open.
    Open(WindowHandle<SavePromptDialog>),
}

/// The main window: menu strip, toolbar row, dock area with the document well and the tool window pane, auto-hide
/// strips and status bar.
#[derive(Debug)]
pub struct MainWindow {
    /// The menu strip.
    menu_strip: Entity<MenuStrip>,
    /// The docked tool windows around the document well.
    dock_area: Entity<DockArea>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents, whose save prompt the main window shows in a dialog window.
    documents: Entity<DocumentWell>,
    /// The window of the save prompt.
    save_prompt_window: SavePromptWindow,
    /// The history list under Navigate Backward (NAVHIST-010).
    history_list: ToolbarList,
    /// The list under New Project (FILECMD-011).
    new_project_list: ToolbarList,
    /// The list under Undo (UNDOREDO-020).
    undo_list: ToolbarList<UndoListPopup>,
    /// The list under Redo (UNDOREDO-020).
    redo_list: ToolbarList<UndoListPopup>,
    /// The main window's own focus, for when no tool window holds it.
    focus_handle: FocusHandle,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    /// Creates the main window's content, with the tool windows of `docking`. Closing the main window runs File >
    /// Exit: Rustide quits, floating tool windows included, unless documents have unsaved changes, in which case the
    /// save prompt decides (EDITOR-121). While `documents` holds a save prompt, it shows in a modal dialog window.
    pub fn new(
        solution: Entity<SolutionService>,
        docking: Entity<DockingService>,
        documents: Entity<DocumentWell>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let menus = menus_with_groups(context);
        let menu_strip = context.new(|_| MenuStrip::new(menus));
        let dock_area = context.new(|area_context| DockArea::new(docking, documents.clone(), window, area_context));
        let closing_documents = documents.clone();
        window.on_window_should_close(context, move |_, close_app| {
            let outcome = CommandDispatcher::run(EXIT, &CommandArguments::default(), close_app);
            outcome == CommandOutcome::Completed && closing_documents.read(close_app).save_prompt().is_none()
        });
        let focus_handle = context.focus_handle();
        let mut subscriptions = vec![
            context.observe_in(&solution, window, |_, solution, window, context| {
                let title = solution
                    .read(context)
                    .session()
                    .map_or_else(|| PRODUCT_NAME.to_owned(), |session| format!("{} - {PRODUCT_NAME}", session.solution().name()));
                window.set_window_title(&title);
                context.notify();
            }),
            context.observe_global_in::<StatusMessage>(window, |_, _, context| context.notify()),
            context.observe_in(&documents, window, |this, _, window, context| this.sync_save_prompt_window(window, context)),
            context.observe_global_in::<NewProjectList>(window, |this, window, context| {
                this.sync_new_project_list(window, context);
                context.notify();
            }),
            context.on_focus(&focus_handle, window, |_, window, context| {
                ToolWindowInUse::leave(context);
                TextFieldInUse::follow_focus(window, context);
            }),
        ];
        if let Some(navigation) = NavigationService::global(context) {
            subscriptions.push(context.observe_in(&navigation, window, |this, navigation, window, context| {
                this.sync_history_list(&navigation, window, context);
                context.notify();
            }));
        }
        if let Some(saving) = SaveService::global(context) {
            subscriptions.push(context.observe(&saving, |_, _, context| context.notify()));
        }
        if let Some(undo) = UndoService::global(context) {
            subscriptions.push(context.observe_in(&undo, window, |this, undo, window, context| {
                this.sync_undo_lists(&undo, window, context);
                context.notify();
            }));
        }
        window.set_window_title(PRODUCT_NAME);
        Self {
            menu_strip,
            dock_area,
            solution,
            documents,
            save_prompt_window: SavePromptWindow::Closed,
            history_list: ToolbarList::default(),
            new_project_list: ToolbarList::default(),
            undo_list: ToolbarList::default(),
            redo_list: ToolbarList::default(),
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    /// Opens the history list's popup under Navigate Backward when `navigation` says the list is open, and closes it when
    /// it says it is closed (NAVHIST-010, NAVHIST-013). The rows are read when the list opens (NAVHIST-042).
    fn sync_history_list(&mut self, navigation: &Entity<NavigationService>, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_open = navigation.read(context).is_list_open();
        self.history_list.sync(is_open, CLOSE_NAVIGATION_HISTORY_LIST, window, context, |origin, popup_window, popup_context| {
            let choices: Vec<MenuChoice> = navigation
                .read(popup_context)
                .rows(popup_context)
                .into_iter()
                .enumerate()
                .map(|(row, navigation_row)| MenuChoice {
                    label: navigation_row.text.into(),
                    is_checked: navigation_row.is_current,
                    command: CHOOSE_FROM_NAVIGATION_HISTORY,
                    arguments: CommandArguments::default().with("row", row.to_string()),
                })
                .collect();
            MenuPopup::with_choices(choices, origin, popup_window, popup_context)
        });
    }

    /// Opens the popup of the New Project list under its button when the list is open, and closes it when it is closed
    /// (FILECMD-011).
    fn sync_new_project_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_open = NewProjectList::is_open(context);
        self.new_project_list.sync(is_open, CLOSE_NEW_PROJECT_LIST, window, context, |origin, popup_window, popup_context| {
            MenuPopup::new(NewProjectList::rows(), origin, popup_window, popup_context)
        });
    }

    /// Opens the list under Undo or Redo when `undo` says it is open, and closes it when it says it is closed (UNDOREDO-020, UNDOREDO-028).
    fn sync_undo_lists(&mut self, undo: &Entity<UndoService>, window: &mut Window, context: &mut Context<'_, Self>) {
        let lists = [(UndoDirection::Undo, CLOSE_UNDO_LIST, &mut self.undo_list), (UndoDirection::Redo, CLOSE_REDO_LIST, &mut self.redo_list)];
        for (direction, close_command, list) in lists {
            let is_open = undo.read(context).is_list_open(direction);
            list.sync(is_open, close_command, window, context, |origin, popup_window, popup_context| {
                UndoListPopup::new(undo.clone(), direction, origin, popup_window, popup_context)
            });
        }
    }

    /// Returns the toolbar row: the grip, then the main toolbar's buttons, those with a list recording where the list hangs
    /// from (MAINWIN-012, MAINWIN-039 to MAINWIN-044). A press on the row leaves the focus where it is, so a button acts on
    /// what the user is working in (FILECMD-005).
    fn render_toolbar_row(&self, theme: &Theme, context: &Context<'_, Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let items = toolbar_with_groups(context).into_iter().map(|item| -> AnyElement {
            match item {
                ToolbarItem::Button(button) => match button.drop_down_command() {
                    Some(NAVIGATION_HISTORY_LIST) => button.recording_bounds(self.history_list.button()).into_any_element(),
                    Some(NEW_PROJECT_LIST) => button.recording_bounds(self.new_project_list.button()).into_any_element(),
                    Some(UNDO_LIST) => button.recording_bounds(self.undo_list.button()).into_any_element(),
                    Some(REDO_LIST) => button.recording_bounds(self.redo_list.button()).into_any_element(),
                    Some(_) | None => button.into_any_element(),
                },
                ToolbarItem::Separator => toolbar_separator(context).mr(px(metrics.toolbar_group_gap.get())).into_any_element(),
            }
        });
        div()
            .on_any_mouse_down(|_, row_window, _| row_window.prevent_default())
            .flex()
            .flex_row()
            .items_center()
            .h(px(metrics.toolbar_row_height.get()))
            .flex_none()
            .pl(px(12.0))
            .child(
                div().w(px(5.0)).h(px(17.0)).mr(px(metrics.toolbar_grip_gap.get())).child(dot_grip(DotGripOrientation::Vertical, to_color(colors.grip_dots))),
            )
            .children(items)
    }

    /// Opens the save prompt's dialog window when the document well holds a prompt and none is open, and closes it
    /// once the prompt is answered.
    fn sync_save_prompt_window(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_wanted = self.documents.read(context).save_prompt().is_some();
        match (&self.save_prompt_window, is_wanted) {
            (SavePromptWindow::Closed, true) => self.open_save_prompt_window(window, context),
            (SavePromptWindow::Open(_), false) => self.close_save_prompt_window(context),
            (SavePromptWindow::Closed | SavePromptWindow::Opening, false) | (SavePromptWindow::Opening | SavePromptWindow::Open(_), true) => {}
        }
    }

    /// Opens the save prompt's dialog window, centered on the main window. The operating system makes the active
    /// window its parent, so the main window is activated first. The size is the dialog's whole size, title bar
    /// included, which is what the pinned gpui sizes for a dialog window on Windows.
    fn open_save_prompt_window(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let metrics = ActiveTheme::of(context).metrics;
        let dialog_size = size(px(metrics.save_prompt_width.get()), px(metrics.save_prompt_height.get()));
        let bounds = Bounds::centered_at(window.bounds().center(), dialog_size);
        window.activate_window();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(PRODUCT_NAME.into()), ..TitlebarOptions::default() }),
            kind: WindowKind::Dialog,
            is_resizable: false,
            is_minimizable: false,
            ..WindowOptions::default()
        };
        let documents = self.documents.clone();
        let opening = context.open_window(options, move |dialog_window, dialog_app| {
            dialog_app.new(|dialog_context| SavePromptDialog::new(documents, dialog_window, dialog_context))
        });
        self.save_prompt_window = SavePromptWindow::Opening;
        context
            .spawn(async move |this, task_context| {
                let opened = opening.await;
                let recorded = this.update(task_context, |this, this_context| match opened {
                    Ok(handle) => {
                        this.save_prompt_window = SavePromptWindow::Open(handle);
                        if this.documents.read(this_context).save_prompt().is_none() {
                            this.close_save_prompt_window(this_context);
                        }
                    }
                    Err(error) => {
                        // The prompt stays answerable through automation, as it is without a window.
                        tracing::warn!(%error, "the save prompt window could not be opened");
                        this.save_prompt_window = SavePromptWindow::Closed;
                    }
                });
                if recorded.is_err() {
                    tracing::debug!("the main window closed while the save prompt window opened");
                }
            })
            .detach();
    }

    /// Closes the save prompt's dialog window.
    fn close_save_prompt_window(&mut self, context: &mut Context<'_, Self>) {
        if let SavePromptWindow::Open(handle) = mem::replace(&mut self.save_prompt_window, SavePromptWindow::Closed)
            && handle.update(context, |_, dialog_window, _| dialog_window.remove_window()).is_err()
        {
            tracing::debug!("the save prompt window was closed already");
        }
    }

    /// Returns the row that holds the menu strip, the Search button and the solution name badge.
    fn render_menu_row(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let search_command = CommandId::new("window.search");
        let search_text = if CommandDispatcher::is_implemented(context, search_command) { colors.text_secondary } else { colors.not_implemented_text };
        let badge = self.solution.read(context).session().map(|session| {
            div()
                .ml(px(BADGE_GAP))
                .h(px(24.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .bg(to_color(colors.badge_fill))
                .text_color(to_color(colors.text_primary))
                .child(session.solution().name().to_owned())
        });
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(theme.metrics.menu_strip_height.get()))
            .flex_none()
            .child(self.menu_strip.clone())
            .child(div().ml(px(SEPARATOR_GAP - theme.metrics.menu_item_padding.get())).w(px(1.0)).h(px(20.0)).bg(to_color(colors.separator)))
            .child(
                div()
                    .id("search-button")
                    .ml(px(SEARCH_GAP))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(to_color(search_text))
                    .child(icon("search", window))
                    .child("Search")
                    .child(div().w(px(8.0)).flex().justify_center().overflow_hidden().child(icon("dropdown-arrow", window)))
                    .on_click(move |_, _, click_app| run_command(search_command, click_app)),
            )
            .children(badge)
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let toolbar_row = self.render_toolbar_row(&theme, context);
        div()
            .id("main-window")
            .track_focus(&self.focus_handle)
            .on_action(|action: &RunCommandAction, _, action_app| run_command(action.command, action_app))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), |_, _, mouse_app| run_command(NAVIGATE_BACKWARD, mouse_app))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), |_, _, mouse_app| run_command(NAVIGATE_FORWARD, mouse_app))
            .flex()
            .flex_col()
            .size_full()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(colors.frame_background))
            .text_color(to_color(colors.text_secondary))
            .child(self.render_menu_row(&theme, window, context))
            .child(toolbar_row)
            .child(div().h(px(metrics.toolbar_gap.get())).flex_none())
            .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
            .child(render_status_bar(&theme, context))
            .children(self.history_list.popup())
            .children(self.new_project_list.popup())
            .children(self.undo_list.popup())
            .children(self.redo_list.popup())
    }
}

/// Returns the status bar: its message, which is cut off where there is no room for it, with the items that features added after it and at the right end
/// (MAINWIN-033, MAINWIN-035).
fn render_status_bar(theme: &Theme, app: &App) -> impl IntoElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    div()
        .flex()
        .flex_row()
        .items_center()
        .h(px(metrics.status_bar_height.get()))
        .flex_none()
        .pl(px(28.0))
        .bg(to_color(colors.status_bar_fill))
        .text_color(to_color(colors.status_bar_text))
        .child(div().min_w_0().whitespace_nowrap().overflow_hidden().child(StatusMessage::text(app)))
        .children(status_bar_items(app, StatusBarSide::Left))
        .child(div().flex_1())
        .children(status_bar_items(app, StatusBarSide::Right))
}
