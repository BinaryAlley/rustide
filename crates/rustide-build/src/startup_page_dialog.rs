//! The [`StartupPageDialog`] view.

use std::{cell::Cell, ops::Range, path::Path, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, UniformListScrollHandle, Window, canvas, div, point, prelude::FluentBuilder as _, px, relative, size, transparent_black,
    uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogKey, ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent, ModalDialog,
    Scrolled as _, TextField, TextFieldEvent, TooltipView, corner_grip, dialog_drop_down_box, dialog_frame, dialog_text_box, dialog_text_field_style, icon,
    move_focus, radio_button, to_color, to_pixels,
};
use rustide_workspace::LaunchAction;

use crate::{
    configuration_dialogs::{bottom_buttons, dialog_box, dialog_check_box, field_label, run, service_command},
    configuration_service::ConfigurationService,
    launch_profile_commands::ACTIONS,
    startup_page::{PageChoice, PageRow, RowDirection, StartupPage},
    startup_page_commands::{
        APPLY_PAGE, CANCEL_PAGE, CONFIRM_PAGE, COPY_PAGE_PROFILE, DEBUG_TARGET, DELETE_PAGE_PROFILE, DIRECTION_ARGUMENT, DOWN, END_PAGE_RENAME, MOVE_PAGE_ROW,
        NEW_PAGE_PROFILE, RENAME_PAGE_PROFILE, SELECT_PAGE_PROFILE, SELECT_PAGE_ROW, SET_PAGE_ACTION, SET_PAGE_CHOICE, SET_PAGE_PROJECT, SHARE_PAGE_PROFILE,
        TYPE_PAGE_NAME, UP, choice_word,
    },
};

/// The title of the page.
const TITLE: &str = "Configure Startup Projects";
/// How tests find the rows of an open list, with the index behind it.
const LIST_ROW_NAME: &str = "startup-page-choice";
/// The three choices with their labels.
const CHOICES: [(PageChoice, PageControl, &str); 3] = [
    (PageChoice::CurrentSelection, PageControl::CurrentSelection, "Current selection"),
    (PageChoice::Single, PageControl::Single, "Single startup project:"),
    (PageChoice::Multiple, PageControl::Multiple, "Multiple startup projects:"),
];
/// The buttons above the list of profiles, with their icons and tooltips.
const PROFILE_BUTTONS: [(PageControl, &str, &str); 4] = [
    (PageControl::New, "new-item", "New launch profile"),
    (PageControl::Copy, "copy", "Copy the launch profile"),
    (PageControl::Delete, "remove", "Delete the launch profile"),
    (PageControl::Rename, "rename", "Rename the launch profile"),
];
/// The buttons beside the table, with their icons and tooltips.
const ROW_BUTTONS: [(PageControl, &str, &str); 2] =
    [(PageControl::Up, "chevron-up", "Start the project earlier"), (PageControl::Down, "chevron-down", "Start the project later")];

/// Where something was drawn last.
type NotedPlace = Rc<Cell<Bounds<Pixels>>>;

/// A control of the page that can have the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageControl {
    /// The choice "Current selection".
    CurrentSelection,
    /// The choice "Single startup project:".
    Single,
    /// The box with the single startup project.
    SingleProject,
    /// The choice "Multiple startup projects:".
    Multiple,
    /// The button that adds a profile.
    New,
    /// The button that copies the profile.
    Copy,
    /// The button that deletes the profile.
    Delete,
    /// The button that renames the profile.
    Rename,
    /// The list of profiles.
    Profiles,
    /// The table.
    Table,
    /// The button that moves the row up.
    Up,
    /// The button that moves the row down.
    Down,
    /// The check box "Share profile".
    Share,
    /// OK.
    Confirm,
    /// Cancel.
    Cancel,
    /// Apply.
    Apply,
}

impl PageControl {
    /// Every control, in the order in which Tab goes through them (REFS-072).
    const ALL: [Self; 16] = [
        Self::CurrentSelection,
        Self::Single,
        Self::SingleProject,
        Self::Multiple,
        Self::New,
        Self::Copy,
        Self::Delete,
        Self::Rename,
        Self::Profiles,
        Self::Table,
        Self::Up,
        Self::Down,
        Self::Share,
        Self::Confirm,
        Self::Cancel,
        Self::Apply,
    ];

    /// Returns what tests find the control as.
    const fn name(self) -> &'static str {
        match self {
            Self::CurrentSelection => "startup-page-current-selection",
            Self::Single => "startup-page-single",
            Self::SingleProject => "startup-page-project",
            Self::Multiple => "startup-page-multiple",
            Self::New => "startup-page-new",
            Self::Copy => "startup-page-copy",
            Self::Delete => "startup-page-delete",
            Self::Rename => "startup-page-rename",
            Self::Profiles => "startup-page-profiles",
            Self::Table => "startup-page-table",
            Self::Up => "startup-page-up",
            Self::Down => "startup-page-down",
            Self::Share => "startup-page-share",
            Self::Confirm => "startup-page-ok",
            Self::Cancel => "startup-page-cancel",
            Self::Apply => "startup-page-apply",
        }
    }

    /// Returns the command that a press of the control runs, with its arguments, or `None` when a press does something else.
    fn command(self, page: &StartupPage) -> Option<(CommandId, CommandArguments)> {
        let plain = CommandArguments::default;
        let choose = |choice: PageChoice| Some((SET_PAGE_CHOICE, plain().with("choice", choice_word(choice))));
        match self {
            Self::CurrentSelection => choose(PageChoice::CurrentSelection),
            Self::Single => choose(PageChoice::Single),
            Self::Multiple => choose(PageChoice::Multiple),
            Self::New => Some((NEW_PAGE_PROFILE, plain())),
            Self::Copy => Some((COPY_PAGE_PROFILE, plain())),
            Self::Delete => Some((DELETE_PAGE_PROFILE, plain())),
            Self::Rename => Some((RENAME_PAGE_PROFILE, plain())),
            Self::Up => Some((MOVE_PAGE_ROW, plain().with(DIRECTION_ARGUMENT, UP))),
            Self::Down => Some((MOVE_PAGE_ROW, plain().with(DIRECTION_ARGUMENT, DOWN))),
            Self::Share => {
                let is_shared = page.selected_profile().is_some_and(|profile| profile.key.is_shared);
                Some((SHARE_PAGE_PROFILE, plain().with("isShared", (!is_shared).to_string())))
            }
            Self::Confirm => Some((CONFIRM_PAGE, plain())),
            Self::Cancel => Some((CANCEL_PAGE, plain())),
            Self::Apply => Some((APPLY_PAGE, plain())),
            Self::SingleProject | Self::Profiles | Self::Table => None,
        }
    }

    /// Returns whether the control can be used now.
    fn is_enabled(self, page: &StartupPage, app: &App) -> bool {
        match self {
            Self::SingleProject => !page.is_writing() && page.choice() == PageChoice::Single,
            Self::Profiles | Self::Table => !page.is_writing() && page.choice() == PageChoice::Multiple,
            Self::Up => !page.is_writing() && page.can_move(RowDirection::Up),
            Self::Down => !page.is_writing() && page.can_move(RowDirection::Down),
            Self::CurrentSelection
            | Self::Single
            | Self::Multiple
            | Self::New
            | Self::Copy
            | Self::Delete
            | Self::Rename
            | Self::Share
            | Self::Confirm
            | Self::Cancel
            | Self::Apply => self.command(page).is_some_and(|(command, _)| CommandDispatcher::is_enabled(app, command)),
        }
    }
}

/// The page "Configure Startup Projects" in its window (REFS-040 to REFS-043, REFS-066 to REFS-072).
pub(crate) struct StartupPageDialog {
    /// What holds the draft.
    service: Entity<ConfigurationService>,
    /// The focus of each control, in the order of [`PageControl::ALL`].
    focuses: Vec<(PageControl, FocusHandle)>,
    /// The box for the name of a profile.
    name_field: Entity<TextField>,
    /// Whether the box for the name was shown when the page was drawn last.
    was_renaming: bool,
    /// The open list of a box.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the box with the single startup project is.
    project_box: NotedPlace,
    /// How far the profiles are scrolled, and their scroll bar.
    profile_scroll: (UniformListScrollHandle, ListScrollBar),
    /// How far the table is scrolled, and its scroll bar.
    table_scroll: (UniformListScrollHandle, ListScrollBar),
    /// What the view follows.
    _subscriptions: Vec<Subscription>,
}

impl StartupPageDialog {
    /// Opens the window of the page of `service`.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(service: &Entity<ConfigurationService>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let shown = service.clone();
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.startup_page_minimum_width), to_pixels(metrics.startup_page_minimum_height));
        ModalDialog::open_resizable(
            app,
            TITLE.into(),
            service_command(service, CANCEL_PAGE),
            smallest,
            |_, measure_app| {
                let largest = &ActiveTheme::of(measure_app).metrics;
                size(to_pixels(largest.startup_page_width), to_pixels(largest.startup_page_height))
            },
            move |window, context| Self::new(shown, window, context),
        )
    }

    /// Creates the view, with the focus on the choice that is on.
    fn new(service: Entity<ConfigurationService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let name_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let focuses: Vec<(PageControl, FocusHandle)> = PageControl::ALL.into_iter().map(|control| (control, context.focus_handle())).collect();
        let choice = service.read(context).startup_page.as_ref().map(StartupPage::choice);
        let first = CHOICES.iter().find(|(known, ..)| Some(*known) == choice).map(|(_, control, _)| *control);
        if let Some((_, focus)) = focuses.iter().find(|(control, _)| Some(*control) == first) {
            window.focus(focus, context);
        }
        let name_focus = name_field.focus_handle(context);
        let subscriptions = vec![
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.take_typed_name(field_context),
                TextFieldEvent::Submitted(_) => end_renaming(true, field_context),
                TextFieldEvent::Cancelled => end_renaming(false, field_context),
            }),
            context.observe(&service, |this, _, service_context| this.follow(service_context)),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
            context.on_blur(&name_focus, window, |this, _, blur_context| {
                if this.page(blur_context).is_some_and(|page| page.renaming().is_some() && page.renaming_problem().is_none()) {
                    end_renaming(true, blur_context);
                }
            }),
        ];
        Self {
            service,
            focuses,
            name_field,
            was_renaming: false,
            popup: None,
            project_box: NotedPlace::default(),
            profile_scroll: (UniformListScrollHandle::new(), ListScrollBar::default()),
            table_scroll: (UniformListScrollHandle::new(), ListScrollBar::default()),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the draft, while the page is open.
    fn page<'app>(&self, app: &'app App) -> Option<&'app StartupPage> {
        self.service.read(app).startup_page.as_ref()
    }

    /// Returns the control that has the focus.
    fn focused(&self, window: &Window) -> Option<PageControl> {
        self.focuses.iter().find(|(_, focus)| focus.is_focused(window)).map(|(control, _)| *control)
    }

    /// Gives `control` the focus.
    fn focus_on(&self, control: PageControl, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some((_, focus)) = self.focuses.iter().find(|(known, _)| *known == control) {
            window.focus(focus, context);
        }
    }

    /// Draws the page again, with the name in its box that others typed.
    fn follow(&self, context: &mut Context<'_, Self>) {
        let typed = self.page(context).and_then(StartupPage::renaming).map(str::to_owned);
        if let Some(text) = typed.filter(|text| self.name_field.read(context).text() != text) {
            self.name_field.update(context, |field, field_context| field.set_text(&text, field_context));
        }
        context.notify();
    }

    /// Tells the draft what stands in the box for the name.
    fn take_typed_name(&self, context: &mut Context<'_, Self>) {
        let text = self.name_field.read(context).text().to_owned();
        if self.page(context).and_then(StartupPage::renaming).is_some_and(|known| known != text) {
            run(TYPE_PAGE_NAME, &CommandArguments::default().with("text", text), context);
        }
    }

    /// Presses `control`, if it can be used: it runs its command or opens its list.
    fn press(&mut self, control: PageControl, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        if !control.is_enabled(page, context) {
            return;
        }
        if let Some((command, arguments)) = control.command(page) {
            run(command, &arguments, context);
        } else if control == PageControl::SingleProject {
            self.open_project_list(window, context);
        } else if control == PageControl::Table {
            self.cycle_action(context);
        }
    }

    /// Gives the selected row the next action (REFS-072).
    fn cycle_action(&self, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let Some(row) = page.selected_row().and_then(|place| page.rows().get(place)) else { return };
        let place = ACTIONS.iter().position(|(_, action)| *action == row.action).unwrap_or_default();
        if let Some((word, _)) = ACTIONS.iter().cycle().nth(place + 1) {
            run(SET_PAGE_ACTION, &CommandArguments::default().with("action", *word), context);
        }
    }

    /// Opens the list of the projects, sorted by name, below its box.
    fn open_project_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let chosen = page.single_project().map(|project| project.path.clone());
        let mut projects: Vec<_> = page.projects().iter().collect();
        projects.sort_by_cached_key(|project| project.label.to_lowercase());
        let choices = projects.into_iter().map(|project| MenuChoice {
            label: project.label.clone().into(),
            is_checked: Some(&project.path) == chosen.as_ref(),
            command: SET_PAGE_PROJECT,
            arguments: CommandArguments::default().with("project", project.path.to_string_lossy()),
        });
        let choices = choices.collect();
        self.open_list(choices, self.project_box.get(), window, context);
    }

    /// Opens the list of the actions for the project at `path` below its box at `place`.
    fn open_action_list(&mut self, path: &Path, place: Bounds<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let action = page.selected_row().and_then(|row| page.rows().get(row)).and_then(|row| row.action);
        let choices = ACTIONS.map(|(word, known)| MenuChoice {
            label: action_label(known).into(),
            is_checked: known == action,
            command: SET_PAGE_ACTION,
            arguments: CommandArguments::default().with("project", path.to_string_lossy()).with("action", word),
        });
        self.open_list(choices.into(), place, window, context);
    }

    /// Opens a list of `choices` below the box at `place`.
    fn open_list(&mut self, choices: Vec<MenuChoice>, place: Bounds<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let origin = point(place.left(), place.bottom() - px(1.0));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(place.size.width, LIST_ROW_NAME));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.popup = None;
                popup_context.notify();
            }
        });
        self.popup = Some((popup, subscription));
        context.notify();
    }

    /// Does what the key of `event` says to the page (REFS-072). An open list and the box for the name keep their own keys.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.popup.is_some() {
            return;
        }
        let is_typing = self.name_field.focus_handle(context).is_focused(window);
        let focused = self.focused(window);
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) if self.page(context).is_some_and(|page| page.renaming().is_some()) => end_renaming(false, context),
            Some(DialogKey::GiveUp) => run(CANCEL_PAGE, &CommandArguments::default(), context),
            Some(DialogKey::Confirm) if is_typing => end_renaming(true, context),
            Some(DialogKey::Confirm) => self.press(focused.filter(|control| is_button(*control)).unwrap_or(PageControl::Confirm), window, context),
            Some(DialogKey::Press) if is_typing => return,
            Some(DialogKey::Press) => {
                if let Some(control) = focused {
                    self.press(control, window, context);
                }
            }
            Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let controls = self.enabled_controls(context);
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            None if is_typing || !self.press_list_key(event, focused, window, context) => return,
            None => {}
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the focus of each control that can be used now, in order.
    fn enabled_controls(&self, app: &App) -> Vec<FocusHandle> {
        let Some(page) = self.page(app) else { return Vec::new() };
        self.focuses.iter().filter(|(control, _)| control.is_enabled(page, app)).map(|(_, focus)| focus.clone()).collect()
    }

    /// Does what a key means to the list of profiles or the table, if one of them is `focused`, and returns whether it means anything.
    fn press_list_key(&mut self, event: &KeyDownEvent, focused: Option<PageControl>, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let (key, modifiers) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let is_alt_alone = modifiers.alt && modifiers.number_of_modifiers() == 1;
        match (focused, key) {
            (Some(PageControl::Profiles), "f2") if !modifiers.modified() => self.press(PageControl::Rename, window, context),
            (Some(PageControl::Profiles), "delete") if !modifiers.modified() => self.press(PageControl::Delete, window, context),
            (Some(PageControl::Profiles), "up" | "down") if !modifiers.modified() => self.select_profile_beside(key == "down", context),
            (Some(PageControl::Table), "up") if is_alt_alone => self.move_row(PageControl::Up, window, context),
            (Some(PageControl::Table), "down") if is_alt_alone => self.move_row(PageControl::Down, window, context),
            (Some(PageControl::Table), "up" | "down") if !modifiers.modified() => self.select_row_beside(key == "down", context),
            _ => return false,
        }
        true
    }

    /// Moves the selected row as the button `control` does, and keeps it in view.
    fn move_row(&mut self, control: PageControl, window: &mut Window, context: &mut Context<'_, Self>) {
        self.press(control, window, context);
        if let Some(row) = self.page(context).and_then(StartupPage::selected_row) {
            self.table_scroll.0.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    /// Selects the next profile that can be selected, below the selected one or above it.
    fn select_profile_beside(&self, is_down: bool, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let is_choosable = |place: &usize| page.profiles().get(*place).is_some_and(|profile| !profile.is_duplicate);
        let next = match (page.selected_place(), is_down) {
            (Some(place), true) => (place + 1..page.profiles().len()).find(is_choosable),
            (Some(place), false) => (0..place).rev().find(is_choosable),
            (None, _) => (0..page.profiles().len()).find(is_choosable),
        };
        if let Some((place, profile)) = next.and_then(|place| page.profiles().get(place).map(|profile| (place, profile))) {
            let arguments = profile_arguments(&profile.key.name, profile.key.is_shared);
            self.profile_scroll.0.scroll_to_item(place, ScrollStrategy::Nearest);
            run(SELECT_PAGE_PROFILE, &arguments, context);
        }
    }

    /// Selects the row below the selected one or above it, or the first one.
    fn select_row_beside(&self, is_down: bool, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let next = match (page.selected_row(), is_down) {
            (Some(row), true) => row + 1,
            (Some(row), false) => row.saturating_sub(1),
            (None, _) => 0,
        };
        if let Some(project) = page.rows().get(next).and_then(|row| page.project_of(*row)) {
            let arguments = CommandArguments::default().with("project", project.path.to_string_lossy());
            self.table_scroll.0.scroll_to_item(next, ScrollStrategy::Nearest);
            run(SELECT_PAGE_ROW, &arguments, context);
        }
    }

    /// Gives the box for the name the focus when the renaming begins, and the list when it ends.
    fn follow_renaming(&mut self, is_renaming: bool, window: &mut Window, context: &mut Context<'_, Self>) {
        let name_focus = self.name_field.focus_handle(context);
        if is_renaming && !self.was_renaming {
            window.focus(&name_focus, context);
            let length = self.name_field.read(context).text().len();
            self.name_field.update(context, |field, field_context| field.select_range(0..length, field_context));
        } else if !is_renaming && self.was_renaming && name_focus.is_focused(window) {
            self.focus_on(PageControl::Profiles, window, context);
        }
        self.was_renaming = is_renaming;
    }

    /// Returns `shown` as `control`: found by its name, tracking its focus and showing it, and pressed by a click.
    fn as_control(&self, control: PageControl, shown: Div, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let focus = self.focuses.iter().find(|(known, _)| *known == control).map(|(_, focus)| focus.clone());
        let is_focused = focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        shown
            .id(control.name())
            .debug_selector(move || control.name().to_owned())
            .when_some(focus, |element, focus| element.track_focus(&focus))
            .when(is_focused, |element| element.border_color(to_color(theme.colors.focus_outline)))
            .on_click(context.listener(move |this, _: &ClickEvent, click_window, click_context| {
                this.focus_on(control, click_window, click_context);
                this.press(control, click_window, click_context);
            }))
    }

    /// Returns the row of the choice `choice` (REFS-041).
    fn render_choice(&self, (choice, control, label): (PageChoice, PageControl, &'static str), window: &Window, context: &Context<'_, Self>) -> Stateful<Div> {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_chosen = self.page(context).is_some_and(|page| page.choice() == choice);
        let name = SharedString::from(format!("{}-radio", control.name()));
        let row = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(to_pixels(metrics.dialog_list_gap))
            .h(to_pixels(metrics.startup_page_row_height))
            .border_1()
            .border_color(transparent_black())
            .child(radio_button(is_chosen, &name, metrics.dialog_radio_size, colors.dialog_check_box_outline, colors.dialog_check_box_mark))
            .child(label);
        self.as_control(control, row, &theme, window, context)
    }

    /// Returns the box with the single startup project.
    fn render_project_box(&self, page: &StartupPage, window: &Window, context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let label = page.single_project().map_or_default(|project| SharedString::from(project.label.clone()));
        let is_enabled = PageControl::SingleProject.is_enabled(page, context);
        let shown = dialog_box(label, self.popup.is_some(), is_enabled, window, context).child(note_place(&self.project_box));
        div().flex_none().pl(to_pixels(theme.metrics.startup_page_indent)).child(self.as_control(PageControl::SingleProject, shown, &theme, window, context))
    }

    /// Returns a button that shows only the icon of `button`.
    fn render_icon_button(
        &self,
        (control, icon_name, tooltip): (PageControl, &'static str, &'static str),
        page: &StartupPage,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Stateful<Div> {
        let theme = ActiveTheme::of(context);
        let is_enabled = control.is_enabled(page, context);
        let shown = div()
            .flex_none()
            .size(to_pixels(theme.metrics.startup_page_button_size))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(to_color(theme.colors.grid_border))
            .bg(to_color(theme.colors.dialog_button_fill))
            .child(icon(icon_name, window).when(!is_enabled, |glyph| glyph.opacity(DISABLED_OPACITY)));
        self.as_control(control, shown, &theme, window, context).tooltip(TooltipView::builder(tooltip))
    }

    /// Returns the buttons above the list of profiles, the list, and "Share profile" (REFS-042).
    fn render_profiles(&self, page: &StartupPage, window: &Window, context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.configuration_dialog_inner_gap);
        let buttons = PROFILE_BUTTONS.map(|button| self.render_icon_button(button, page, window, context));
        let rows = uniform_list(
            "startup-page-profile-rows",
            page.profiles().len(),
            context.processor(|this, range: Range<usize>, row_window, row_context| {
                range.filter_map(|place| this.render_profile(place, row_window, row_context)).collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.profile_scroll.0)
        .flex_1()
        .min_h_0();
        let base = self.profile_scroll.0.0.borrow().base_handle.with_rows_of(to_pixels(metrics.startup_page_row_height));
        let bar = self.profile_scroll.1.render(&base, "startup-page-profile-scroll", |dialog: &mut Self| &mut dialog.profile_scroll.1, &theme, context);
        let list = self.list_frame(PageControl::Profiles, &theme, window).flex().child(rows).child(bar);
        let is_shared = page.selected_profile().is_some_and(|profile| profile.key.is_shared);
        let can_share = PageControl::Share.is_enabled(page, context);
        let share = dialog_check_box(is_shared, "Share profile", can_share, "startup-page-share-box", context);
        let share = div().flex_none().mt(to_pixels(metrics.configuration_dialog_gap)).border_1().border_color(transparent_black()).child(share);
        div()
            .flex_none()
            .w(to_pixels(metrics.startup_page_list_width))
            .flex()
            .flex_col()
            .child(div().flex_none().flex().gap(to_pixels(metrics.configuration_dialog_gap)).pb(gap).children(buttons))
            .child(list)
            .child(self.as_control(PageControl::Share, share, &theme, window, context))
    }

    /// Returns the frame of the list of profiles or of the table, which shows whether it has the focus.
    fn list_frame(&self, control: PageControl, theme: &Theme, window: &Window) -> Div {
        let focus = self.focuses.iter().find(|(known, _)| *known == control).map(|(_, focus)| focus.clone());
        let is_focused = focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        div()
            .debug_selector(move || control.name().to_owned())
            .when_some(focus, |frame, focus| frame.track_focus(&focus))
            .relative()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(to_color(if is_focused { theme.colors.focus_outline } else { theme.colors.grid_border }))
            .bg(to_color(theme.colors.grid_fill))
    }

    /// Returns the row of the profile at `place`, with the box for its name while it is renamed.
    fn render_profile(&self, place: usize, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let page = self.page(context)?;
        let profile = page.profiles().get(place)?;
        let is_selected = page.selected_place() == Some(place);
        let is_live = PageControl::Profiles.is_enabled(page, context) && !profile.is_duplicate;
        let arguments = profile_arguments(&profile.key.name, profile.key.is_shared);
        let shown = if is_selected && page.renaming().is_some() {
            dialog_text_box(&self.name_field, SharedString::default(), window, context)
        } else {
            div().truncate().child(SharedString::from(profile.key.name.clone()))
        };
        let row = div()
            .id(("startup-page-profile", place))
            .debug_selector(move || format!("startup-page-profile-{place}"))
            .h(to_pixels(metrics.startup_page_profile_height))
            .w_full()
            .px(to_pixels(metrics.configuration_dialog_gap))
            .flex()
            .items_center()
            .text_color(to_color(if is_live { colors.grid_cell_text } else { colors.text_disabled }))
            .when(is_selected, |selected| selected.bg(to_color(colors.unfocused_selection_fill)))
            .when(is_live, |live| {
                live.on_click(context.listener(move |this, _: &ClickEvent, click_window, click_context| {
                    let is_other = this.page(click_context).is_some_and(|clicked| clicked.selected_place() != Some(place));
                    if is_other {
                        run(SELECT_PAGE_PROFILE, &arguments, click_context);
                    }
                    if this.page(click_context).is_some_and(|clicked| clicked.renaming().is_none()) {
                        this.focus_on(PageControl::Profiles, click_window, click_context);
                    }
                }))
            })
            .child(div().flex_1().min_w_0().child(shown));
        Some(row.into_any_element())
    }

    /// Returns the table with its headings, and the arrows beside it (REFS-068).
    fn render_table(&self, page: &StartupPage, window: &Window, context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let heading = |text: &'static str, color| {
            table_cell(&theme).px(to_pixels(metrics.configuration_dialog_gap)).text_color(to_color(color)).child(div().truncate().child(text))
        };
        let headings = div()
            .flex_none()
            .flex()
            .h(to_pixels(metrics.configuration_grid_heading_height))
            .bg(to_color(colors.grid_heading_fill))
            .border_b_1()
            .border_color(to_color(colors.grid_line))
            .child(heading("Project", colors.grid_heading_text))
            .child(heading("Action", colors.grid_heading_text))
            .child(heading(DEBUG_TARGET, colors.not_implemented_text).debug_selector(|| "startup-page-debug-target".to_owned()));
        let rows = uniform_list(
            "startup-page-table-rows",
            page.rows().len(),
            context.processor(|this, range: Range<usize>, row_window, row_context| {
                range.filter_map(|place| this.render_row(place, row_window, row_context)).collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.table_scroll.0)
        .flex_1()
        .min_h_0();
        let base = self.table_scroll.0.0.borrow().base_handle.with_rows_of(to_pixels(metrics.startup_page_row_height));
        let bar = self.table_scroll.1.render(&base, "startup-page-table-scroll", |dialog: &mut Self| &mut dialog.table_scroll.1, &theme, context);
        let table = self
            .list_frame(PageControl::Table, &theme, window)
            .min_w_0()
            .flex()
            .flex_col()
            .child(headings)
            .child(div().relative().flex_1().min_h_0().flex().child(rows).child(bar));
        let arrows = ROW_BUTTONS.map(|button| self.render_icon_button(button, page, window, context));
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .gap(to_pixels(metrics.configuration_dialog_gap))
            .child(table)
            .child(div().flex_none().flex().flex_col().gap(to_pixels(metrics.configuration_dialog_gap)).children(arrows))
    }

    /// Returns the row of the table at `place`: the project, its action and its debug target, which is not implemented yet.
    fn render_row(&self, place: usize, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let page = self.page(context)?;
        let row: PageRow = *page.rows().get(place)?;
        let project = page.project_of(row)?;
        let is_live = PageControl::Table.is_enabled(page, context);
        let can_change = is_live && page.can_change_selected();
        let (path, noted) = (project.path.clone(), NotedPlace::default());
        let action_place = Rc::clone(&noted);
        let action = dialog_box(action_label(row.action), false, can_change, window, context)
            .debug_selector(move || format!("startup-page-action-{place}"))
            .child(note_place(&noted))
            .when(can_change, |action_box| {
                action_box.on_mouse_down(
                    MouseButton::Left,
                    context.listener(move |this, _: &MouseDownEvent, down_window, down_context| {
                        down_context.stop_propagation();
                        this.focus_on(PageControl::Table, down_window, down_context);
                        run(SELECT_PAGE_ROW, &CommandArguments::default().with("project", path.to_string_lossy()), down_context);
                        this.open_action_list(&path, action_place.get(), down_window, down_context);
                    }),
                )
            });
        let arguments = CommandArguments::default().with("project", project.path.to_string_lossy());
        let shown = div()
            .id(ElementId::NamedInteger("startup-page-row".into(), u64::try_from(place).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("startup-page-row-{place}"))
            .h(to_pixels(metrics.startup_page_row_height))
            .w_full()
            .flex()
            .items_center()
            .text_color(to_color(if is_live { colors.grid_cell_text } else { colors.text_disabled }))
            .when(page.selected_row() == Some(place), |selected| selected.bg(to_color(colors.unfocused_selection_fill)))
            .when(is_live, |live| {
                live.on_mouse_down(
                    MouseButton::Left,
                    context.listener(move |this, _: &MouseDownEvent, down_window, down_context| {
                        this.focus_on(PageControl::Table, down_window, down_context);
                        run(SELECT_PAGE_ROW, &arguments, down_context);
                    }),
                )
            })
            .child(table_cell(&theme).px(to_pixels(metrics.configuration_dialog_gap)).child(div().truncate().child(SharedString::from(project.label.clone()))))
            .child(table_cell(&theme).child(action))
            .child(table_cell(&theme).child(dialog_drop_down_box(SharedString::default(), false, window, context)));
        Some(shown.into_any_element())
    }

    /// Returns a line for each file that cannot be read, and one with why the page cannot be written or was not (REFS-061, REFS-067).
    fn render_messages(&self, page: &StartupPage, theme: &Theme, app: &App) -> Div {
        let service = self.service.read(app);
        let message = page.message().map(str::to_owned).or_else(|| service.page_problem(app));
        let lines = service.profiles.read(app).problems().into_iter().chain(message);
        let shown = lines.enumerate().map(|(place, line)| {
            div().debug_selector(move || format!("startup-page-message-{place}")).text_color(to_color(theme.colors.wrong_field)).child(SharedString::from(line))
        });
        div().flex_none().flex().flex_col().pt(to_pixels(theme.metrics.configuration_dialog_gap)).children(shown)
    }

    /// Returns OK, Cancel and Apply.
    fn render_buttons(&self, page: &StartupPage, app: &App) -> Div {
        let metrics = &ActiveTheme::of(app).metrics;
        let buttons = [
            ("OK", PageControl::Confirm, CONFIRM_PAGE, DialogButtonRole::Default),
            ("Cancel", PageControl::Cancel, CANCEL_PAGE, DialogButtonRole::Plain),
            ("Apply", PageControl::Apply, APPLY_PAGE, DialogButtonRole::Plain),
        ];
        let shown = buttons.into_iter().filter_map(|(label, control, command, role)| {
            let (_, focus) = self.focuses.iter().find(|(known, _)| *known == control)?;
            let button = DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
                .with_size(metrics.configuration_dialog_button_width, metrics.dialog_button_height)
                .enabled_when(control.is_enabled(page, app))
                .with_selector(control.name());
            Some(button.into_any_element())
        });
        bottom_buttons(shown.collect(), app)
    }
}

impl Render for StartupPageDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let give_up = service_command(&self.service, CANCEL_PAGE);
        let is_renaming = self.page(context).is_some_and(|page| page.renaming().is_some());
        self.follow_renaming(is_renaming, window, context);
        let context: &Context<'_, Self> = context;
        let Some(page) = self.page(context) else { return dialog_frame(TITLE.into(), &give_up, div(), window, context) };
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let [current_selection, single, multiple] = CHOICES.map(|choice| self.render_choice(choice, window, context));
        let is_multiple = page.choice() == PageChoice::Multiple;
        let label_color = if is_multiple { theme.colors.text_primary } else { theme.colors.text_disabled };
        let several = div()
            .flex_1()
            .min_h_0()
            .pl(to_pixels(metrics.startup_page_indent))
            .flex()
            .gap(to_pixels(metrics.configuration_dialog_inset))
            .child(self.render_profiles(page, window, context))
            .child(self.render_table(page, window, context));
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.configuration_dialog_inset))
            .pt(to_pixels(metrics.configuration_dialog_inset))
            .child(current_selection)
            .child(single)
            .child(self.render_project_box(page, window, context))
            .child(multiple)
            .child(field_label("Launch profiles", context).pl(to_pixels(metrics.startup_page_indent)).text_color(to_color(label_color)))
            .child(several)
            .child(self.render_messages(page, &theme, context))
            .child(self.render_buttons(page, context));
        let grip = corner_grip(false, to_color(theme.colors.grip_dots));
        dialog_frame(TITLE.into(), &give_up, body, window, context)
            .child(div().absolute().right_0().bottom_0().size(to_pixels(metrics.options_grip_size)).child(grip))
            .capture_key_down(context.listener(Self::press_key))
            .children(self.popup.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// How much of an icon is seen on a button that cannot be pressed.
const DISABLED_OPACITY: f32 = 0.4;

/// Returns whether Enter presses `control` when it has the focus, rather than OK (REFS-072).
const fn is_button(control: PageControl) -> bool {
    match control {
        PageControl::New
        | PageControl::Copy
        | PageControl::Delete
        | PageControl::Rename
        | PageControl::Up
        | PageControl::Down
        | PageControl::Confirm
        | PageControl::Cancel
        | PageControl::Apply => true,
        PageControl::CurrentSelection
        | PageControl::Single
        | PageControl::SingleProject
        | PageControl::Multiple
        | PageControl::Profiles
        | PageControl::Table
        | PageControl::Share => false,
    }
}

/// Returns the label of `action` in the table.
const fn action_label(action: Option<LaunchAction>) -> &'static str {
    match action {
        None => "None",
        Some(LaunchAction::Start) => "Start",
        Some(LaunchAction::StartWithoutDebugging) => "Start without debugging",
    }
}

/// Returns the arguments that name a profile.
fn profile_arguments(name: &str, is_shared: bool) -> CommandArguments {
    CommandArguments::default().with("profile", name).with("shared", is_shared.to_string())
}

/// Returns an empty cell of the table: a third of its width.
fn table_cell(theme: &Theme) -> Div {
    div().w(relative(1.0 / 3.0)).min_w_0().h_full().flex().flex_col().justify_center().border_r_1().border_color(to_color(theme.colors.grid_line))
}

/// Returns what notes in `noted` where the element around it is drawn.
fn note_place(noted: &NotedPlace) -> Div {
    let noted = Rc::clone(noted);
    div().absolute().inset_0().child(canvas(move |bounds, _, _| noted.set(bounds), |_, (), _, _| {}).size_full())
}

/// Ends the renaming: takes the typed name if `is_kept` says so, and gives it up otherwise.
fn end_renaming(is_kept: bool, app: &mut App) {
    run(END_PAGE_RENAME, &CommandArguments::default().with("keep", is_kept.to_string()), app);
}
