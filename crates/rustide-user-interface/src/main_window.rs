//! The [`MainWindow`] type: the frame around everything (MAINWIN-001 to MAINWIN-036).

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CommandDispatcher, DockArea, DockingService, DocumentWell, DotGripOrientation, MenuStrip, RunCommandAction, SolutionService, StatusMessage,
    dot_grip, icon, main_menus, to_color,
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
    /// The main window's own focus, for when no tool window holds it.
    focus_handle: FocusHandle,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    /// Creates the main window's content, with the tool windows of `docking`. Closing the main window quits
    /// Rustide, floating tool windows included.
    pub fn new(
        solution: Entity<SolutionService>,
        docking: Entity<DockingService>,
        documents: Entity<DocumentWell>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let menu_strip = context.new(|_| MenuStrip::new(main_menus()));
        let dock_area = context.new(|area_context| DockArea::new(docking, documents, window, area_context));
        window.on_window_should_close(context, |_, close_app| {
            close_app.quit();
            true
        });
        let subscriptions = vec![
            context.observe_in(&solution, window, |_, solution, window, context| {
                let title = solution
                    .read(context)
                    .session()
                    .map_or_else(|| PRODUCT_NAME.to_owned(), |session| format!("{} - {PRODUCT_NAME}", session.solution().name()));
                window.set_window_title(&title);
                context.notify();
            }),
            context.observe_global_in::<StatusMessage>(window, |_, _, context| context.notify()),
        ];
        window.set_window_title(PRODUCT_NAME);
        Self { menu_strip, dock_area, solution, focus_handle: context.focus_handle(), _subscriptions: subscriptions }
    }

    /// Returns the row that holds the menu strip, the Search button and the solution name badge.
    fn render_menu_row(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let search_command = CommandId::new("window.search");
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
                    .text_color(to_color(colors.text_secondary))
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
        let toolbar_row = div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(metrics.toolbar_row_height.get()))
            .flex_none()
            .pl(px(12.0))
            .child(div().w(px(5.0)).h(px(17.0)).child(dot_grip(DotGripOrientation::Vertical, to_color(colors.grip_dots))));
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
    }
}
