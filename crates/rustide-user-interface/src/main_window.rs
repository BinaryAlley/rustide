//! The [`MainWindow`] type: the frame around everything (MAINWIN-001 to MAINWIN-036).

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, NavigationDirection, ParentElement as _, Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CHOOSE_FROM_NAVIGATION_HISTORY, CLOSE_NAVIGATION_HISTORY_LIST, CLOSE_NEW_PROJECT_LIST, CLOSE_REDO_LIST, CLOSE_UNDO_LIST, CommandDispatcher,
    DebugService, DockArea, DockingEvent, DockingService, DocumentWell, DotGripOrientation, FloatingHost, MenuChoice, MenuPopup, MenuPopupEvent, MenuStrip,
    ModalDialog, NAVIGATE_BACKWARD, NAVIGATE_FORWARD, NAVIGATION_HISTORY_LIST, NEW_PROJECT_LIST, NavigationService, QuestionId, QuestionService, REDO_LIST,
    SolutionService, StatusMessage, ToolbarItem, UNDO_LIST, UndoDirection, WindowActivation, dot_grip,
    floating_documents::FloatingDocuments,
    floating_panels::FloatingPanels,
    focus_holder::FocusHolder,
    icon,
    key_bindings::run_shortcut,
    main_window_overlay::{MainWindowOverlays, main_window_overlays},
    menu_group::menus_with_groups,
    modal_dialog::modal_blocker,
    new_project_commands::NewProjectList,
    question_dialog::QuestionDialog,
    quiet_moment::QuietMoment,
    save_service::SaveService,
    shell_commands::EXIT,
    shown_toolbars::ShownToolbars,
    status_bar::render_status_bar,
    status_bar_item::StatusBarMenuRequest,
    text_field_in_use::TextFieldInUse,
    to_color,
    tool_window_in_use::ToolWindowInUse,
    toolbar_group::{second_row_with_groups, toolbar_with_groups},
    toolbar_list::ToolbarList,
    toolbar_separator,
    toolbars_menu::toolbars_menu_rows,
    undo_list_popup::UndoListPopup,
    undo_service::UndoService,
};

/// The window title when no solution is open.
const PRODUCT_NAME: &str = "Rustide";

/// The space between the "Help" menu and the separator after it.
const SEPARATOR_GAP: f32 = 16.0;

/// The space between the separator and the Search button.
const SEARCH_GAP: f32 = 15.0;

/// The space between the Search button and the solution name badge.
const BADGE_GAP: f32 = 22.0;

/// Runs `command` without arguments, as a click does.
fn run_command(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "command run from the main window");
}

/// The main window: menu strip, toolbar row, dock area with the document well and the tool window pane, auto-hide
/// strips and status bar.
#[derive(Debug)]
pub struct MainWindow {
    /// The menu strip.
    menu_strip: Entity<MenuStrip>,
    /// The docked tool windows around the document well.
    dock_area: Entity<DockArea>,
    /// The floating tool windows that are inside this window, where they are (DOCK-070).
    floating_panels: Entity<FloatingPanels>,
    /// The windows of the floating documents, and the guides while one is dragged in this window (DOCWELL-061).
    floating_documents: Entity<FloatingDocuments>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The question whose dialog is open, and that dialog.
    question_dialog: Option<(QuestionId, ModalDialog)>,
    /// The history list under Navigate Backward (NAVHIST-010).
    history_list: ToolbarList,
    /// The list under New Project (FILECMD-011).
    new_project_list: ToolbarList,
    /// The list under Undo (UNDOREDO-020).
    undo_list: ToolbarList<UndoListPopup>,
    /// The list under Redo (UNDOREDO-020).
    redo_list: ToolbarList<UndoListPopup>,
    /// The open documents, of which the active one gets the focus when its place is gone.
    documents: Entity<DocumentWell>,
    /// The menu that a status bar item opened above the bar (GITBAR-012) or a right click on the toolbar row at the pointer (MENUBAR-054), and the
    /// subscription to its events.
    open_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The main window's own focus, for when neither a document nor a tool window holds it.
    focus_handle: FocusHandle,
    /// What held the focus last.
    focus_holder: FocusHolder,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    /// Creates the main window's content, with the tool windows of `docking`. Closing the main window runs File >
    /// Exit: Rustide quits, floating tool windows included, unless something has unsaved changes, in which case a
    /// question decides (EDITOR-121, EXITING-005). While a question is open, it shows in a dialog, and every other window takes no
    /// clicks and keys (QUESTION-035).
    pub fn new(
        solution: Entity<SolutionService>,
        docking: Entity<DockingService>,
        documents: Entity<DocumentWell>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let menu_strip = context.new(|strip_context| MenuStrip::reading(menus_with_groups, strip_context));
        let focus_subscriptions = Self::watch_focus(&docking, window, context);
        let dock_area = context.new(|area_context| DockArea::new(docking.clone(), documents.clone(), window, area_context));
        let host = docking.read(context).floating_host();
        documents.update(context, |well, _| well.set_floating_host(host));
        let well_view = dock_area.read(context).document_well().clone();
        let floating_documents = context.new(|windows_context| FloatingDocuments::new(documents.clone(), solution.clone(), well_view, window, windows_context));
        let floating_panels = context.new(|panels_context| FloatingPanels::new(docking, dock_area.clone(), floating_documents.clone(), panels_context));
        window
            .on_window_should_close(context, |_, close_app| CommandDispatcher::run(EXIT, &CommandArguments::default(), close_app) == CommandOutcome::Completed);
        let focus_handle = context.focus_handle();
        let mut subscriptions = vec![
            context.observe_in(&solution, window, |this, _, window, context| {
                this.show_title(window, context);
                context.notify();
            }),
            context.observe_global_in::<StatusMessage>(window, |_, _, context| context.notify()),
            context.observe_global_in::<MainWindowOverlays>(window, |_, _, context| context.notify()),
            context.observe_global_in::<ShownToolbars>(window, |_, _, context| context.notify()),
            context.observe_global_in::<NewProjectList>(window, |this, window, context| {
                this.sync_new_project_list(window, context);
                context.notify();
            }),
            context.on_focus(&focus_handle, window, |_, window, context| {
                ToolWindowInUse::leave(context);
                TextFieldInUse::follow_focus(window, context);
            }),
        ];
        subscriptions.extend(focus_subscriptions);
        subscriptions.extend(Self::watch_questions(context));
        subscriptions.extend(Self::watch_services(context, window));
        window.set_window_title(PRODUCT_NAME);
        ModalDialog::set_main_window(context, window.window_handle());
        WindowActivation::report(window, context);
        Self {
            menu_strip,
            dock_area,
            floating_panels,
            floating_documents,
            solution,
            question_dialog: None,
            history_list: ToolbarList::default(),
            new_project_list: ToolbarList::default(),
            undo_list: ToolbarList::default(),
            redo_list: ToolbarList::default(),
            documents,
            open_menu: None,
            focus_handle,
            focus_holder: FocusHolder::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Shows the title: the name of the open solution, what its debugging session does, and the product's name, or that name alone without a solution
    /// (DEBUGRUN-002).
    fn show_title(&self, window: &mut Window, app: &App) {
        let Some(session) = self.solution.read(app).session() else { return window.set_window_title(PRODUCT_NAME) };
        let name = session.solution().name();
        let title = match DebugService::phase(app).title_words() {
            Some(words) => format!("{name} ({words}) - {PRODUCT_NAME}"),
            None => format!("{name} - {PRODUCT_NAME}"),
        };
        window.set_window_title(&title);
    }

    /// Subscribes the window to the services that are there, if they are: the navigation history, saving, undo and the debugging session.
    fn watch_services(context: &mut Context<'_, Self>, window: &mut Window) -> Vec<Subscription> {
        let mut subscriptions = Vec::new();
        if let Some(debug) = DebugService::existing(context) {
            subscriptions.push(context.observe_in(&debug, window, |this, _, window, context| this.show_title(window, context)));
        }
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
        subscriptions
    }

    /// Moves the focus on when its place is gone (DOCK-044): what held it is no longer in this window, or the floating window closed that had the keyboard. In
    /// that case the user goes on in the main window, where a tool window that docked again keeps the focus it was given.
    fn watch_focus(docking: &Entity<DockingService>, window: &mut Window, context: &mut Context<'_, Self>) -> [Subscription; 2] {
        [
            context.on_focus_lost(window, |this, window, context| {
                if !this.focus_holder.is_gone(window, context) {
                    return;
                }
                let left = window.focused(context);
                // The window is being drawn now, and a focus that moves meanwhile is not drawn until something else is.
                context.defer_in(window, move |main_window, drawn_window, main_context| {
                    if drawn_window.focused(main_context) == left {
                        main_window.focus_where_work_goes_on(drawn_window, main_context);
                    }
                });
            }),
            context.subscribe_in(docking, window, |this, _, event: &DockingEvent, window, context| match event {
                DockingEvent::WorkGoesOnInMainWindow => {
                    window.activate_window();
                    if ToolWindowInUse::current(context).is_none() {
                        this.focus_where_work_goes_on(window, context);
                    }
                }
                DockingEvent::FocusRequested(_) | DockingEvent::PositionMenuRequested(_) | DockingEvent::Closed(_) | DockingEvent::FloatingWindowMoved(_) => {}
            }),
        ]
    }

    /// Gives the focus to the active document, or to this window when no document is open, or the active one floats in a window that has the focus itself.
    fn focus_where_work_goes_on(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let well = self.documents.read(context);
        let is_elsewhere = well.floating_host() == FloatingHost::OwnWindow;
        let here = well.active().filter(|entry| !is_elsewhere || !well.is_floating(entry.path()));
        let handle = here.map_or_else(|| self.focus_handle.clone(), |entry| entry.focus_handle().clone());
        window.focus(&handle, context);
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

    /// Opens the menu that a status bar item asked for above the bar, and forgets it once it was dismissed (GITBAR-012).
    fn sync_status_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(request) = StatusBarMenuRequest::take(context) else { return };
        let popup = context.new(|popup_context| MenuPopup::new_above(request.items, request.origin, window, popup_context));
        self.keep_menu(popup, context);
    }

    /// Opens the menu of the toolbars at `position` (MENUBAR-054).
    fn open_toolbars_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let rows = toolbars_menu_rows(context);
        if rows.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(rows, position, window, popup_context));
        self.keep_menu(popup, context);
        context.notify();
    }

    /// Shows `popup`, in place of the menu that is open, until it is dismissed.
    fn keep_menu(&mut self, popup: Entity<MenuPopup>, context: &mut Context<'_, Self>) {
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_menu = None;
                context.notify();
            }
        });
        self.open_menu = Some((popup, subscription));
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
    /// what the user is working in (FILECMD-005). A press with the right button opens the menu of the toolbars, also when all of them are hidden (MENUBAR-054).
    fn render_toolbar_row(&self, theme: &Theme, context: &Context<'_, Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let shown_items = toolbar_with_groups(context);
        let grip = (!shown_items.is_empty()).then(|| {
            div().w(px(5.0)).h(px(17.0)).mr(px(metrics.toolbar_grip_gap.get())).child(dot_grip(DotGripOrientation::Vertical, to_color(colors.grip_dots)))
        });
        let items = shown_items.into_iter().map(|item| -> AnyElement {
            match item {
                ToolbarItem::Button(button) => match button.drop_down_command() {
                    Some(NAVIGATION_HISTORY_LIST) => button.recording_bounds(self.history_list.button()).into_any_element(),
                    Some(NEW_PROJECT_LIST) => button.recording_bounds(self.new_project_list.button()).into_any_element(),
                    Some(UNDO_LIST) => button.recording_bounds(self.undo_list.button()).into_any_element(),
                    Some(REDO_LIST) => button.recording_bounds(self.redo_list.button()).into_any_element(),
                    Some(_) | None => button.into_any_element(),
                },
                ToolbarItem::DropDownBox(_) | ToolbarItem::SearchBox(_) | ToolbarItem::Control(_) => item.into_any_element(),
                ToolbarItem::Separator => toolbar_separator(context).mr(px(metrics.toolbar_group_gap.get())).into_any_element(),
            }
        });
        Self::toolbar_row_frame(theme, context).children(grip).children(items)
    }

    /// Returns the second row of the toolbar, or `None` while no feature has something to show there (MAINWIN-052). It is as the first one otherwise.
    fn render_second_toolbar_row(theme: &Theme, context: &Context<'_, Self>) -> Option<Div> {
        let shown_items = second_row_with_groups(context);
        if shown_items.is_empty() {
            return None;
        }
        let metrics = &theme.metrics;
        let grip = dot_grip(DotGripOrientation::Vertical, to_color(theme.colors.grip_dots));
        let items = shown_items.into_iter().map(|item| match item {
            ToolbarItem::Separator => toolbar_separator(context).mr(px(metrics.toolbar_group_gap.get())).into_any_element(),
            ToolbarItem::Button(_) | ToolbarItem::DropDownBox(_) | ToolbarItem::SearchBox(_) | ToolbarItem::Control(_) => item.into_any_element(),
        });
        let row = Self::toolbar_row_frame(theme, context).debug_selector(|| "second-toolbar-row".to_owned());
        Some(row.child(div().w(px(5.0)).h(px(17.0)).mr(px(metrics.toolbar_grip_gap.get())).child(grip)).children(items))
    }

    /// Returns a row of the toolbar without its controls: its height, and what a press on it does.
    fn toolbar_row_frame(theme: &Theme, context: &Context<'_, Self>) -> Div {
        div()
            .on_any_mouse_down(|_, row_window, _| row_window.prevent_default())
            .on_mouse_down(
                MouseButton::Right,
                context.listener(|this, event: &MouseDownEvent, window, context| this.open_toolbars_menu(event.position, window, context)),
            )
            .flex()
            .flex_row()
            .items_center()
            .h(px(theme.metrics.toolbar_row_height.get()))
            .flex_none()
            .pl(px(12.0))
    }

    /// Keeps the question's dialog in step with the open question, and stops every key that goes to another window than the open dialog's, before a shortcut
    /// can take it (QUESTION-035). Each key, and each window that becomes active, begins the time anew for which a question waits (QUESTION-040).
    fn watch_questions(context: &mut Context<'_, Self>) -> [Subscription; 3] {
        [
            context.observe_global::<QuestionService>(Self::sync_question_dialog),
            WindowActivation::observe(context, |_, context| QuietMoment::begin_anew(context)),
            context.intercept_keystrokes(|_, key_window, key_app| {
                QuietMoment::begin_anew(key_app);
                if ModalDialog::blocks(key_window, key_app) {
                    key_app.stop_propagation();
                }
            }),
        ]
    }

    /// Shows the open question in its dialog, and closes the dialog once the question is answered. A question that follows from an answer gets a dialog of its
    /// own, over the same window.
    fn sync_question_dialog(&mut self, context: &mut Context<'_, Self>) {
        let open = QuestionService::open_to_show(context);
        let wanted = open.as_ref().map(|question| question.id);
        if wanted == self.question_dialog.map(|(shown, _)| shown) {
            return;
        }
        if let Some((_, dialog)) = self.question_dialog.take() {
            dialog.close(context);
        }
        self.question_dialog = open.and_then(|question| {
            let id = question.id;
            // A question that must not cover the options window is refused before it is open (OPTIONS-005), so its dialog is not refused here.
            let dialog = QuestionDialog::open(question, context).inspect_err(|error| tracing::warn!(%error, "a question has no dialog"));
            Some((id, dialog.ok().flatten()?))
        });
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

impl Focusable for MainWindow {
    /// Returns the focus of the window itself, for when neither a document nor a tool window can have it.
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.focus_holder.record(window, context);
        self.sync_status_menu(window, context);
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let status_bar = render_status_bar(&theme, window, context);
        let toolbar_row = self.render_toolbar_row(&theme, context);
        let second_toolbar_row = Self::render_second_toolbar_row(&theme, context);
        div()
            .id("main-window")
            .track_focus(&self.focus_handle)
            .on_action(run_shortcut)
            .on_modifiers_changed(context.listener(|this, event: &ModifiersChangedEvent, _, context| {
                this.dock_area.update(context, |area, area_context| area.modifiers_changed(event.modifiers, area_context));
            }))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), |_, _, mouse_app| run_command(NAVIGATE_BACKWARD, mouse_app))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), |_, _, mouse_app| run_command(NAVIGATE_FORWARD, mouse_app))
            .flex()
            .flex_col()
            .size_full()
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(colors.frame_background))
            .text_color(to_color(colors.text_secondary))
            .child(QuietMoment::press_watch())
            .child(self.render_menu_row(&theme, window, context))
            .child(toolbar_row)
            .children(second_toolbar_row)
            .child(div().h(px(metrics.toolbar_gap.get())).flex_none())
            .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
            .child(status_bar)
            // What comes after them, and everything that is drawn later, such as menus, tooltips and the dock guides, lies above the panels.
            .child(self.floating_panels.clone())
            .child(self.floating_documents.clone())
            .children(self.history_list.popup())
            .children(self.new_project_list.popup())
            .children(self.undo_list.popup())
            .children(self.redo_list.popup())
            .children(main_window_overlays(window, context))
            .children(self.open_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(modal_blocker(window, context))
    }
}
