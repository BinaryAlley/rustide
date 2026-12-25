//! The [`BreakpointBar`] type.

use std::path::{Path, PathBuf};

use gpui::{
    App, ClickEvent, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render, Stateful, StatefulInteractiveElement as _, Styled,
    Subscription, Window, div,
};
use rustide_commands::CommandId;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, BreakpointService, CommandDispatcher, DocumentWell, to_color, to_pixels};
use rustide_workspace::BreakpointBinding;

use crate::{
    breakpoint_commands::{SETTINGS, SWITCH},
    breakpoint_margin::{arguments_for, switch_word},
    breakpoint_target::{breakpoints_on, file_name},
    statement_search::find_member,
};

/// The bar that shows while the pointer is on the dot of a breakpoint: two links and the place, and why it is not bound (BREAKPOINT-013, BREAKPOINT-015). It
/// follows its breakpoint while it is open.
pub(crate) struct BreakpointBar {
    /// The breakpoints.
    service: Entity<BreakpointService>,
    /// The file.
    path: PathBuf,
    /// The line beside which it opened.
    line: u32,
    /// The member that holds the breakpoint, once it is found.
    member: Option<String>,
    /// The subscription to the breakpoints.
    _subscription: Subscription,
}

impl BreakpointBar {
    /// Creates the bar for the breakpoints of `service` on `line` of the file at `path`.
    pub(crate) fn new(service: &Entity<BreakpointService>, path: &Path, line: u32, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(service, |_, _, observer_context| observer_context.notify());
        Self { service: service.clone(), path: path.to_path_buf(), line, member: None, _subscription: subscription }
    }

    /// Finds the member that holds the breakpoint of `bar`, in what `documents` show, and puts it into the bar.
    pub(crate) fn find_member(bar: &Entity<Self>, documents: &Entity<DocumentWell>, app: &mut App) {
        let this = bar.read(app);
        let path = this.path.clone();
        let place = breakpoints_on(this.service.read(app), &path, this.line).first().map(|listed| listed.breakpoint.statement.start);
        let Some(place) = place else { return };
        let shown = bar.downgrade();
        find_member(&path, place, documents, app, move |member, found_app| {
            let told = shown.update(found_app, |open, context| {
                open.member = Some(member);
                context.notify();
            });
            if told.is_err() {
                tracing::debug!("the bar of a breakpoint closed before its member was found");
            }
        });
    }

    /// Returns the link `label` that runs `command` for the breakpoints of the line.
    fn render_link(&self, command: CommandId, label: &'static str, theme: &Theme, app: &App) -> Stateful<Div> {
        let color = if CommandDispatcher::is_implemented(app, command) { theme.colors.link_text } else { theme.colors.not_implemented_text };
        let arguments = arguments_for(&self.path, self.line);
        div().id(label).debug_selector(move || format!("breakpoint-bar-{label}")).text_color(to_color(color)).hover(Styled::underline).child(label).on_click(
            move |_: &ClickEvent, _: &mut Window, click_app: &mut App| {
                let outcome = CommandDispatcher::run(command, &arguments, click_app);
                tracing::debug!(?outcome, "a link of the bar of a breakpoint was clicked");
            },
        )
    }

    /// Returns the place of the breakpoint in words, and why it is not bound.
    fn lines(&self, app: &App) -> Vec<String> {
        let service = self.service.read(app);
        let there = breakpoints_on(service, &self.path, self.line);
        let Some(first) = there.first() else { return Vec::new() };
        let member = self.member.as_ref().map_or_default(|name| format!(" ('{name}')"));
        let place = format!("Location: {}, line {} character {}{member}", file_name(&self.path), first.breakpoint.line(), first.breakpoint.column());
        let reason = match service.binding(first.id, app) {
            Some(BreakpointBinding::NotBound { reason }) => Some(reason),
            Some(BreakpointBinding::Unknown | BreakpointBinding::Bound { .. }) | None => None,
        };
        [Some(place), reason].into_iter().flatten().collect()
    }
}

impl Render for BreakpointBar {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let word = switch_word(&breakpoints_on(self.service.read(context), &self.path, self.line));
        let links = div()
            .flex()
            .items_center()
            .h(to_pixels(metrics.breakpoint_bar_height))
            .gap(to_pixels(metrics.tooltip_text_inset))
            .child(self.render_link(SETTINGS, "Settings", &theme, context))
            .child(self.render_link(SWITCH, word, &theme, context));
        let texts = self.lines(context).into_iter().enumerate().map(|(index, line)| {
            let row = div().debug_selector(move || format!("breakpoint-bar-line-{index}"));
            row.flex().items_center().min_h(to_pixels(metrics.breakpoint_bar_line_height)).child(line)
        });
        div()
            .debug_selector(|| "breakpoint-bar".to_owned())
            .min_w(to_pixels(metrics.breakpoint_bar_width))
            .px(to_pixels(metrics.tooltip_text_inset))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .text_color(to_color(theme.colors.text_primary))
            .bg(to_color(theme.colors.menu_fill))
            .border_1()
            .border_color(to_color(theme.colors.menu_border))
            .child(links)
            .children(texts)
    }
}
