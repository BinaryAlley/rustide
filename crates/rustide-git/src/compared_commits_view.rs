//! How the tab of two commits or two branches is drawn: the comparison of the chosen file at the left, and both ends with their files at the right
//! (COMPARE-073, COMPARE-074, COMPARE-077).

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, ListScrollBar, ToolbarButtonBounds, radio_button, to_color, to_pixels};

use crate::{
    ComparedEnd, ComparedWay,
    changes_model::{shown_in_lines, shown_on_one_line},
    compared_commits_commands::{COMPARE_NEWEST_COMMITS, SET_COMPARED_WAY, SHOW_COMPARED_COMMIT, SWITCH_COMPARED_BRANCHES, compared_files_menu},
    compared_commits_tab::{ComparedCommitsTab, ShownFile},
    files_section::{filter_box, options_button},
    history_window::render_person_line,
};

/// One of the two ends in the part at the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// The one at the left of the comparison.
    Base,
    /// The one at its right.
    Compare,
}

impl Side {
    /// Returns what the commands call it.
    const fn name(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Compare => "compare",
        }
    }

    /// Returns what stands before it.
    const fn label(self) -> &'static str {
        match self {
            Self::Base => "Base:",
            Self::Compare => "Compare:",
        }
    }

    /// Returns the scroll bar of its message.
    const fn message_bar(self) -> fn(&mut ComparedCommitsTab) -> &mut ListScrollBar {
        match self {
            Self::Base => |tab| &mut tab.base_message_bar,
            Self::Compare => |tab| &mut tab.compare_message_bar,
        }
    }
}

impl Render for ComparedCommitsTab {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.hand_focus_on(window, context);
        self.hand_filter_focus_on(window, context);
        let theme = ActiveTheme::of(context);
        div()
            .debug_selector(|| "git-compared-commits".to_owned())
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().children(self.render_reason_to_read(&theme)).child(self.render_file(&theme)))
            .child(self.render_part(&theme, window, context))
            .children(self.menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

impl ComparedCommitsTab {
    /// Returns the line that says why both ends could not be read (COMPARE-073), or which branch has moved (COMPARE-077), with the link that reads them anew.
    fn render_reason_to_read(&self, theme: &Theme) -> Option<AnyElement> {
        let (sentence, name, link_name, link_text) = match (self.problem(), self.moved.as_slice()) {
            (Some(problem), _) => (shown_on_one_line(problem), "git-compared-failed", "git-compared-try-again", "Try Again"),
            (None, []) => return None,
            (None, [branch]) => (format!("{branch} has moved since it was compared."), "git-compared-moved", "git-compared-newest", "Compare the Newest"),
            (None, _) => ("Both branches have moved since they were compared.".to_owned(), "git-compared-moved", "git-compared-newest", "Compare the Newest"),
        };
        let line = div()
            .debug_selector(move || name.to_owned())
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(theme.metrics.git_history_gap_large))
            .p(to_pixels(theme.metrics.git_history_gap_medium))
            .border_b_1()
            .border_color(to_color(theme.colors.git_box_border))
            .child(div().min_w_0().truncate().child(sentence))
            .child(link(link_name, link_text, (COMPARE_NEWEST_COMMITS, CommandArguments::default()), theme));
        Some(line.into_any_element())
    }

    /// Returns the comparison of the chosen file, or what stands in its place.
    fn render_file(&self, theme: &Theme) -> AnyElement {
        if let ShownFile::Comparison(comparison) = &self.shown {
            return div().flex_1().min_h_0().child(comparison.clone()).into_any_element();
        }
        let (sentence, selector) = match &self.shown {
            ShownFile::Sentence(sentence) => (Some(sentence.clone()), "git-compared-sentence"),
            // The line above says why nothing could be read.
            ShownFile::Nothing | ShownFile::Comparison(_) if self.compared.is_none() && self.problem().is_some() => (None, "git-compared-sentence"),
            ShownFile::Nothing | ShownFile::Comparison(_) if self.is_reading() => (Some("Reading what differs...".into()), "git-compared-sentence"),
            ShownFile::Nothing | ShownFile::Comparison(_) => match self.compared.as_ref().map(|compared| compared.files.is_empty()) {
                Some(true) => (Some("Both have the same files.".into()), "git-compared-sentence"),
                Some(false) => (Some("Choose a file to compare.".into()), "git-compared-choose"),
                None => (None, "git-compared-sentence"),
            },
        };
        div()
            .debug_selector(move || selector.to_owned())
            .flex_1()
            .min_h_0()
            .p(to_pixels(theme.metrics.git_history_details_inset))
            .text_color(to_color(theme.colors.text_secondary))
            .children(sentence)
            .into_any_element()
    }

    /// Returns the part at the right: both ends, what they are compared by, and their files.
    fn render_part(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let is_of_branches = self.is_of_branches();
        let switch = is_of_branches.then(|| link("git-compared-switch", "Switch Branches", (SWITCH_COMPARED_BRANCHES, CommandArguments::default()), theme));
        let heading = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .child(div().debug_selector(|| "git-compared-heading".to_owned()).flex_1().font_weight(FontWeight::BOLD).child(if is_of_branches {
                "Comparing Branches"
            } else {
                "Comparing Commits"
            }))
            .children(switch);
        let mut part = div()
            .debug_selector(|| "git-compared-part".to_owned())
            .flex_none()
            .w(to_pixels(metrics.git_history_details_width))
            .h_full()
            .border_l_1()
            .border_color(to_color(colors.git_box_border))
            .p(to_pixels(metrics.git_history_details_inset))
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .child(heading);
        let Some(compared) = &self.compared else { return part.into_any_element() };
        for (side, end, scroll) in [Side::Base, Side::Compare].into_iter().zip([&compared.base, &compared.compare]).zip(&self.message_scrolls).map(flat) {
            part = part.children(self.render_end(side, end, scroll, theme, context));
        }
        if is_of_branches {
            part = part.child(self.render_ways(compared.way, theme));
        }
        part.child(self.render_files_heading(theme, window, context))
            .children(self.is_filter_shown.then(|| filter_box("compared", &self.filter_field, |_| {}, theme, window, context)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(to_pixels(metrics.git_history_message_edit_min_height))
                    .border_1()
                    .border_color(to_color(colors.git_box_border))
                    .child(self.tree.clone()),
            )
            .into_any_element()
    }

    /// Returns the line above the files: their number, and the "..." button at its right end (COMPARE-078).
    fn render_files_heading(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let bounds = ToolbarButtonBounds::default();
        let button_bounds = Rc::clone(&bounds);
        let open_menu = context.listener(move |this: &mut Self, _: &ClickEvent, menu_window: &mut Window, click_context: &mut Context<'_, Self>| {
            this.open_menu(&button_bounds, menu_window, click_context);
        });
        let is_implemented = CommandDispatcher::is_menu_implemented(context, &compared_files_menu());
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .debug_selector(|| "git-compared-changes".to_owned())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::BOLD)
                    .children(self.files_heading()),
            )
            .child(options_button("git-compared-menu-button".to_owned(), is_implemented, &bounds, open_menu, theme, window))
            .into_any_element()
    }

    /// Returns the rows of `end`: its name and short id as a link, the message in a box, scrolled by `scroll`, and the author with the date.
    fn render_end(&self, side: Side, end: &ComparedEnd, scroll: &ScrollHandle, theme: &Theme, context: &Context<'_, Self>) -> [AnyElement; 3] {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let named = end.branch_name().map_or_else(|| end.commit.short_id(), |name| format!("{name} ({})", end.commit.short_id()));
        let (link_name, box_name, text_name, bar_name) = match side {
            Side::Base => ("git-compared-base", "git-compared-base-message", "git-compared-base-message-text", "git-compared-base-message-bar"),
            Side::Compare => ("git-compared-compare", "git-compared-compare-message", "git-compared-compare-message-text", "git-compared-compare-message-bar"),
        };
        let show = (SHOW_COMPARED_COMMIT, CommandArguments::default().with("side", side.name()));
        let title = div()
            .flex_none()
            .flex()
            .flex_row()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .child(div().flex_none().child(side.label()))
            .child(link(link_name, shown_on_one_line(&named), show, theme).min_w_0().truncate());
        let bar = match side {
            Side::Base => &self.base_message_bar,
            Side::Compare => &self.compare_message_bar,
        };
        let is_scrolling = bar.is_needed(scroll);
        let scroll_bar = is_scrolling.then(|| bar.render(scroll, bar_name, side.message_bar(), theme, context));
        let room = if is_scrolling { ListScrollBar::WIDTH } else { 0.0 };
        let gap = to_pixels(metrics.git_history_gap_small);
        let message = div()
            .debug_selector(move || box_name.to_owned())
            .relative()
            .flex_none()
            .w_full()
            .min_h(to_pixels(metrics.git_history_message_min_height))
            .max_h(to_pixels(metrics.git_history_message_max_height))
            .flex()
            .flex_col()
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .bg(to_color(colors.git_box_fill))
            .text_color(to_color(colors.git_box_text))
            .child(
                div()
                    .id(text_name)
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .whitespace_normal()
                    .p(gap)
                    .pr(gap + px(room))
                    .child(shown_in_lines(&end.commit.message)),
            )
            .child(bar.keep_in_step(scroll, is_scrolling, context))
            .children(scroll_bar);
        let author = div().flex_none().child(render_person_line(&end.commit.author, "Author", &end.commit.author_date, None, theme));
        [title.into_any_element(), message.into_any_element(), author.into_any_element()]
    }

    /// Returns the choice of what the branches are compared with, of which `chosen` counts (COMPARE-074).
    fn render_ways(&self, chosen: ComparedWay, theme: &Theme) -> AnyElement {
        let can_choose = self.can_choose_way();
        let ways = [
            (ComparedWay::Direct, "git-compared-direct", "Direct comparison"),
            (ComparedWay::SinceParted, "git-compared-since-parted", "Changes since the branches parted"),
        ];
        let rows = ways.map(|(way, selector, label)| {
            let colors = &theme.colors;
            let radio = radio_button(
                way == chosen,
                &SharedString::from(format!("{selector}-radio")),
                theme.metrics.dialog_radio_size,
                colors.dialog_check_box_outline,
                colors.dialog_check_box_mark,
            );
            div()
                .id(selector)
                .debug_selector(move || selector.to_owned())
                .flex()
                .flex_row()
                .items_center()
                .gap(to_pixels(theme.metrics.dialog_list_gap))
                .child(radio)
                .child(label)
                .when(!can_choose, |row| row.text_color(to_color(colors.text_secondary)))
                .when(can_choose, |row| row.on_click(run_on_click((SET_COMPARED_WAY, CommandArguments::default().with("way", way.name())))))
        });
        let reason = (!can_choose).then(|| {
            div()
                .debug_selector(|| "git-compared-nothing-in-common".to_owned())
                .text_color(to_color(theme.colors.text_secondary))
                .child("These branches have no commit in common.")
        });
        div().flex_none().flex().flex_col().gap(to_pixels(theme.metrics.git_history_gap_small)).children(rows).children(reason).into_any_element()
    }
}

/// Returns the three values of a pair in a pair.
fn flat<First, Second, Third>(((first, second), third): ((First, Second), Third)) -> (First, Second, Third) {
    (first, second, third)
}

/// Returns a link with the text `text` that runs a command.
fn link(name: &'static str, text: impl Into<SharedString>, command: (CommandId, CommandArguments), theme: &Theme) -> Stateful<Div> {
    div()
        .id(name)
        .debug_selector(move || name.to_owned())
        .cursor_pointer()
        .text_color(to_color(theme.colors.link_text))
        .hover(Styled::underline)
        .child(text.into())
        .on_click(run_on_click(command))
}

/// Returns what a click does that runs `command` once the event at hand is over.
fn run_on_click((command, arguments): (CommandId, CommandArguments)) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |_, _, click_app| {
        let given = arguments.clone();
        click_app.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &given, app);
            tracing::debug!(%command, ?outcome, "a click in the tab of two compared commits");
        });
    }
}
