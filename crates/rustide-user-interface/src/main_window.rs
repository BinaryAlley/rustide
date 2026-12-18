//! The [`MainWindow`] type: the frame around everything (MAINWIN-001 to MAINWIN-036).

use std::{mem, rc::Rc};

use gpui::{
    AppContext as _, Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, NavigationDirection, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, point, px,
    size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CHOOSE_FROM_NAVIGATION_HISTORY, CLOSE_NAVIGATION_HISTORY_LIST, CommandDispatcher, DockArea, DockingService, DocumentWell, DotGripOrientation,
    MenuChoice, MenuPopup, MenuPopupEvent, MenuStrip, NAVIGATE_BACKWARD, NAVIGATE_FORWARD, NAVIGATION_HISTORY_LIST, NavigationService, RunCommandAction,
    SolutionService, StatusMessage, ToolbarButtonBounds, ToolbarItem, dot_grip, icon, main_menus, main_toolbar, save_prompt_dialog::SavePromptDialog,
    shell_commands::EXIT, to_color,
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
fn run_command(command: CommandId, app: &mut gpui::App) {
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
    /// The navigation history, whose buttons the toolbar row shows; `None` when the shell's commands are not registered.
    navigation: Option<Entity<NavigationService>>,
    /// The open history list and the subscription to its events (NAVHIST-010).
    history_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where Navigate Backward's button was drawn in the last frame, for the history list to hang from.
    history_button: ToolbarButtonBounds,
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
        let menu_strip = context.new(|_| MenuStrip::new(main_menus()));
        let dock_area = context.new(|area_context| DockArea::new(docking, documents.clone(), window, area_context));
        let closing_documents = documents.clone();
        window.on_window_should_close(context, move |_, close_app| {
            let outcome = CommandDispatcher::run(EXIT, &CommandArguments::default(), close_app);
            outcome == CommandOutcome::Completed && closing_documents.read(close_app).save_prompt().is_none()
        });
        let navigation = NavigationService::global(context);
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
        ];
        if let Some(navigation) = &navigation {
            subscriptions.push(context.observe_in(navigation, window, |this, _, window, context| {
                this.sync_history_list(window, context);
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
            navigation,
            history_list: None,
            history_button: Rc::default(),
            focus_handle: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Opens the history list's popup under Navigate Backward when the navigation service says the list is open, and
    /// closes it when it says it is closed (NAVHIST-010, NAVHIST-013). The rows are read when the list opens
    /// (NAVHIST-042). A list closed without a choice gives the focus back to what held it.
    fn sync_history_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(navigation) = self.navigation.clone() else { return };
        let is_open = navigation.read(context).is_list_open();
        if is_open && self.history_list.is_none() {
            let origin = self.history_button.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
            let choices: Vec<MenuChoice> = navigation
                .read(context)
                .rows(context)
                .into_iter()
                .enumerate()
                .map(|(row, navigation_row)| MenuChoice {
                    label: navigation_row.text.into(),
                    is_checked: navigation_row.is_current,
                    command: CHOOSE_FROM_NAVIGATION_HISTORY,
                    arguments: CommandArguments::default().with("row", row.to_string()),
                })
                .collect();
            let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
            let subscription = context.subscribe_in(&popup, window, |_, _, event: &MenuPopupEvent, _, context| match event {
                MenuPopupEvent::Dismissed => run_command(CLOSE_NAVIGATION_HISTORY_LIST, context),
            });
            self.history_list = Some((popup, subscription));
        } else if !is_open && let Some((popup, _)) = self.history_list.take() {
            let focus = popup.read(context).focus().clone();
            if focus.handle().is_focused(window) {
                focus.give_back(window, context);
            }
        }
    }

    /// Returns the toolbar row: the grip, then the main toolbar's buttons, the button whose list is open drawn open
    /// (MAINWIN-012, MAINWIN-039 to MAINWIN-043).
    fn render_toolbar_row(&self, theme: &Theme, context: &Context<'_, Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let is_list_open = self.navigation.as_ref().is_some_and(|navigation| navigation.read(context).is_list_open());
        let items = main_toolbar().into_iter().map(|item| match item {
            ToolbarItem::Button(button) if button.drop_down_command() == Some(NAVIGATION_HISTORY_LIST) => {
                ToolbarItem::Button(button.drop_down_open(is_list_open).recording_bounds(Rc::clone(&self.history_button)))
            }
            ToolbarItem::Button(_) | ToolbarItem::Separator => item,
        });
        div()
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
        let status_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(metrics.status_bar_height.get()))
            .flex_none()
            .pl(px(28.0))
            .bg(to_color(colors.status_bar_fill))
            .text_color(to_color(colors.status_bar_text))
            .child(div().whitespace_nowrap().overflow_hidden().child(StatusMessage::text(context)));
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
            .child(status_bar)
            .children(self.history_list.as_ref().map(|(popup, _)| popup.clone()))
    }
}
