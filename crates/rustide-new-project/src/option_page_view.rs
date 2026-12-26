//! The [`OptionPageView`] type.

use std::mem;

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, prelude::FluentBuilder as _,
};
use rustide_commands::CommandArguments;
use rustide_host_protocol::ProjectKindOptionType;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, MenuChoice, TextField, TextFieldEvent, TooltipView, dialog_text_field_style, icon, to_color, to_pixels};

use crate::{
    dialog_commands::{SET_FRAMEWORK, SET_OPTION, run_later},
    dialog_form::DialogPage,
    dialog_window::dialog_heading,
    new_project_dialog::NewProjectDialog,
    option_page::{OptionPage, OptionRow},
    page_part::{
        ControlLook, NotedPlace, OpenList, box_place, check_row, field_box, kind_line, labelled, list_box, note_place, open_list, problem_row, scroll_to_focus,
    },
};

/// What tests find the rows of an open list as, with their index behind it.
const CHOICE_NAME: &str = "project-option-choice";

/// What the sign beside the framework says.
const FRAMEWORK_DESCRIPTION: &str = "The version of .NET that the project is built for.";

/// The third page of the dialog as its window shows it. It changes the dialog only with commands (NEWPROJ-035 to NEWPROJ-037).
#[derive(Debug)]
pub(crate) struct OptionPageView {
    /// The dialog.
    dialog: Entity<NewProjectDialog>,
    /// The focus of the list of the frameworks.
    framework_focus: FocusHandle,
    /// Where the box of the framework was drawn last.
    framework_place: NotedPlace,
    /// Where that box was drawn last with its label.
    framework_row: NotedPlace,
    /// The control of each option, in the order of the page.
    controls: Vec<OptionControl>,
    /// The open list, if one is, and the name of the option that it belongs to, or none for the framework.
    open_list: Option<(Option<String>, OpenList)>,
    /// How far the page is scrolled.
    scroll: ScrollHandle,
    /// The subscription to the dialog.
    _subscription: Subscription,
}

/// The control of an option.
#[derive(Debug)]
struct OptionControl {
    /// The name of the option.
    name: String,
    /// The focus.
    focus: FocusHandle,
    /// Where its box was drawn last.
    place: NotedPlace,
    /// Where all of it was drawn last, with its label and what is wrong with it.
    row: NotedPlace,
    /// The box to type into, for a text or a number.
    field: Option<(Entity<TextField>, Subscription)>,
}

impl OptionPageView {
    /// Creates the page of `dialog`.
    pub(crate) fn new(dialog: Entity<NewProjectDialog>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.observe(&dialog, |this, _, dialog_context| this.refresh(dialog_context));
        let framework_focus = context.focus_handle();
        Self {
            dialog,
            framework_focus,
            framework_place: NotedPlace::default(),
            framework_row: NotedPlace::default(),
            controls: Vec::new(),
            open_list: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }
    }

    /// Gives the first option the focus (NEWPROJ-110).
    pub(crate) fn begin(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.refresh(context);
        self.scroll.set_offset(Point::default());
        if let Some(first) = self.controls(context).first() {
            window.focus(first, context);
        }
    }

    /// Returns the focus of each option that has an effect, in the order of Tab.
    pub(crate) fn controls(&self, app: &App) -> Vec<FocusHandle> {
        let Some(page) = self.page(app) else { return Vec::new() };
        let framework = page.framework().map(|_| self.framework_focus.clone());
        let usable = page.rows().iter().zip(&self.controls).filter(|(row, _)| row.is_usable).map(|(_, control)| control.focus.clone());
        framework.into_iter().chain(usable).collect()
    }

    /// Scrolls to the option that has the focus (NEWPROJ-110).
    pub(crate) fn scroll_to_focus(&self, window: &Window) {
        let options = self.controls.iter().map(|control| (&control.focus, &control.row));
        scroll_to_focus(&self.scroll, [(&self.framework_focus, &self.framework_row)].into_iter().chain(options), window);
    }

    /// Returns whether a list is open, which gets the keys then.
    pub(crate) const fn has_open_list(&self) -> bool {
        self.open_list.is_some()
    }

    /// Does what the key of `event` says to the option that has the focus, and returns whether it says something to it.
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() || !["space", "down"].contains(&key) {
            return false;
        }
        if self.framework_focus.is_focused(window) {
            self.show_frameworks(window, context);
            return true;
        }
        let Some(index) = self.controls.iter().position(|control| control.focus.is_focused(window)) else { return false };
        let Some(row) = self.page(context).and_then(|page| page.rows().get(index)) else { return false };
        match row.option.option_type {
            ProjectKindOptionType::Choice { .. } => self.show_choices(index, window, context),
            ProjectKindOptionType::YesNo if key == "space" => {
                if !event.is_held {
                    self.press_check_box(index, context);
                }
            }
            ProjectKindOptionType::YesNo | ProjectKindOptionType::Text | ProjectKindOptionType::Number => return false,
        }
        true
    }

    /// Returns the page while it is shown.
    fn page<'app>(&self, app: &'app App) -> Option<&'app OptionPage> {
        self.dialog.read(app).form().filter(|form| form.page == DialogPage::Options).map(|form| &form.options)
    }

    /// Shows the page as it is now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        if self.open_list.as_ref().is_some_and(|(owner, _)| !self.has_list_box(owner.as_deref(), context)) {
            self.open_list = None;
        }
        let Some(rows) = self.page(context).map(|page| page.rows().to_vec()) else { return };
        let is_creating = self.dialog.read(context).is_creating();
        let mut known = mem::take(&mut self.controls);
        for row in &rows {
            let has_field = is_typed(row);
            let kept = known.iter().position(|control| control.name == row.option.name && control.field.is_some() == has_field);
            let control = kept.map_or_else(|| Self::control(row, context), |index| known.swap_remove(index));
            if let Some((field, _)) = &control.field {
                let (text, is_enabled) = (row.value.clone().unwrap_or_default(), row.is_usable && !is_creating);
                field.update(context, |shown, field_context| {
                    if shown.text() != text {
                        shown.set_text(&text, field_context);
                    }
                    if shown.is_enabled() != is_enabled {
                        shown.set_enabled(is_enabled, field_context);
                    }
                });
            }
            self.controls.push(control);
        }
    }

    /// Returns whether the page is shown and has a box with a list for the option called `owner` that can be used, or for the framework without a name.
    fn has_list_box(&self, owner: Option<&str>, app: &App) -> bool {
        self.page(app).is_some_and(|page| match owner {
            None => page.framework().is_some(),
            Some(name) => page.rows().iter().any(|row| row.option.name == name && row.is_usable && !is_typed(row)),
        })
    }

    /// Creates the control of the option in `row`.
    fn control(row: &OptionRow, context: &mut Context<'_, Self>) -> OptionControl {
        let name = row.option.name.clone();
        let field = is_typed(row).then(|| {
            let style = dialog_text_field_style(context);
            let field = context.new(|field_context| TextField::new("", style, field_context).for_user_only());
            let option = name.clone();
            let subscription = context.subscribe(&field, move |this, changed, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => {
                    let text = changed.read(field_context).text().to_owned();
                    let known = this.page(field_context).and_then(|page| page.rows().iter().find(|shown| shown.option.name == option));
                    if known.is_some_and(|shown| shown.value.as_deref().unwrap_or_default() != text) {
                        run_later(SET_OPTION, option_arguments(&option, text), field_context);
                    }
                }
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            });
            (field, subscription)
        });
        let focus = field.as_ref().map_or_else(|| context.focus_handle(), |(shown, _)| shown.focus_handle(context));
        OptionControl { name, focus, place: NotedPlace::default(), row: NotedPlace::default(), field }
    }

    /// Checks the check box of the option at `index`, or takes the mark away.
    fn press_check_box(&self, index: usize, context: &mut Context<'_, Self>) {
        if let Some(row) = self.page(context).and_then(|page| page.rows().get(index)).filter(|row| row.is_usable) {
            let arguments = option_arguments(&row.option.name, if row.is_checked() { "false" } else { "true" });
            run_later(SET_OPTION, arguments, context);
        }
    }

    /// Opens the list of the frameworks.
    fn show_frameworks(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(page) = self.page(context) else { return };
        let choice = |value: &str, name: &str| MenuChoice {
            label: name.to_owned().into(),
            is_checked: page.framework() == Some(value),
            command: SET_FRAMEWORK,
            arguments: CommandArguments::default().with("framework", value),
        };
        let choices = page.frameworks().into_iter().map(|framework| choice(&framework.value, &framework.name)).collect();
        self.show_list(choices, (None, self.framework_place.get()), window, context);
    }

    /// Opens the list of the values of the option at `index`, when it has an effect.
    fn show_choices(&mut self, index: usize, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(row) = self.page(context).and_then(|page| page.rows().get(index)).filter(|row| row.is_usable) else { return };
        let ProjectKindOptionType::Choice { choices } = &row.option.option_type else { return };
        let choices = choices.iter().map(|choice| MenuChoice {
            label: choice.display_name.clone().into(),
            is_checked: row.value.as_ref() == Some(&choice.value),
            command: SET_OPTION,
            arguments: option_arguments(&row.option.name, choice.value.clone()),
        });
        let (choices, owner) = (choices.collect(), row.option.name.clone());
        let Some(place) = self.controls.get(index).map(|control| control.place.get()) else { return };
        self.show_list(choices, (Some(owner), place), window, context);
    }

    /// Opens a list of `choices` below the box at `place`, which belongs to the option called `owner`, unless a project is being created.
    fn show_list(&mut self, choices: Vec<MenuChoice>, (owner, place): (Option<String>, Bounds<Pixels>), window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.dialog.read(context).is_creating() {
            let list = open_list(choices, (place, CHOICE_NAME), |this: &mut Self| this.open_list = None, window, context);
            self.open_list = Some((owner, list));
        }
    }

    /// Returns the box of the frameworks below its label.
    fn render_framework(&self, page: &OptionPage, is_creating: bool, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<Div> {
        let value = page.framework()?;
        let name =
            page.frameworks().into_iter().find(|framework| framework.value == value).map_or_else(|| value.to_owned(), |framework| framework.name.clone());
        let look = ControlLook { selector: "project-framework".into(), is_focused: self.framework_focus.is_focused(window), is_enabled: !is_creating };
        let shown = list_box(name.into(), &look, &self.framework_place, window, context);
        let framework_box = box_place(shown, theme).track_focus(&self.framework_focus).on_mouse_down(
            MouseButton::Left,
            context.listener(|this, _, press_window, press_context| {
                // The list takes the focus from the box, which gets it back when the list closes.
                press_window.focus(&this.framework_focus, press_context);
                press_window.prevent_default();
                this.show_frameworks(press_window, press_context);
            }),
        );
        Some(
            labelled(signed("Framework".into(), &look, Some(FRAMEWORK_DESCRIPTION), theme, window), framework_box, None, theme)
                .child(note_place(&self.framework_row)),
        )
    }

    /// Returns the control of the option in `row`, the one at `index`, with its label and its sign.
    fn render_option(&self, (index, row): (usize, &OptionRow), is_creating: bool, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<Div> {
        let control = self.controls.get(index)?;
        let option = &row.option;
        let look = ControlLook {
            selector: format!("project-option-{}", option.name).into(),
            is_focused: control.focus.is_focused(window),
            is_enabled: row.is_usable && !is_creating,
        };
        let (label, description) = (SharedString::from(option.display_name.clone()), option.description.as_deref());
        let problem = row.problem().map(|sentence| problem_row(format!("{}-problem", look.selector), "error", &sentence, theme, window));
        let option_box = match (&option.option_type, &control.field) {
            (ProjectKindOptionType::YesNo, _) => {
                let box_row = check_row(label, row.is_checked(), &look, theme);
                let pressed = box_row.on_click(context.listener(move |this, _, _, click_context| this.press_check_box(index, click_context)));
                let line = div().min_w_0().track_focus(&control.focus).child(pressed);
                return Some(sign_line(line, &look, description, theme, window).child(note_place(&control.row)));
            }
            (_, Some((field, _))) => field_box(field, SharedString::default(), &look, problem.is_some(), window, context),
            (ProjectKindOptionType::Choice { .. } | ProjectKindOptionType::Text | ProjectKindOptionType::Number, None) => {
                list_box(row.value_text().into(), &look, &control.place, window, context)
            }
        };
        let is_list = control.field.is_none();
        let place = box_place(option_box, theme).when(is_list, |list_place| {
            list_place.track_focus(&control.focus).on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, _, press_window, press_context| {
                    press_window.prevent_default();
                    let is_usable = this.page(press_context).and_then(|page| page.rows().get(index)).is_some_and(|shown| shown.is_usable);
                    if let Some(focus) = this.controls.get(index).filter(|_| is_usable).map(|shown| shown.focus.clone()) {
                        press_window.focus(&focus, press_context);
                        this.show_choices(index, press_window, press_context);
                    }
                }),
            )
        });
        Some(labelled(signed(label, &look, description, theme, window), place, problem, theme).child(note_place(&control.row)))
    }
}

impl Render for OptionPageView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let gap = to_pixels(theme.metrics.project_dialog_filter_gap);
        let dialog = self.dialog.read(context);
        let heading = dialog.form().map_or("", |form| form.heading());
        let is_creating = dialog.is_creating();
        let options: Vec<AnyElement> = self.page(context).map_or_else(Vec::new, |page| {
            let framework = self.render_framework(page, is_creating, &theme, window, context);
            let rows = page.rows().iter().enumerate().filter_map(|row| self.render_option(row, is_creating, &theme, window, context));
            framework.into_iter().chain(rows).map(IntoElement::into_any_element).collect()
        });
        let page = div()
            .id("project-option-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(dialog_heading(heading, &theme))
            .child(div().pt(gap).pb(gap).child(kind_line(dialog.selected_kind(), "project-kind", &theme)))
            .child(div().flex().flex_col().gap(to_pixels(theme.metrics.project_dialog_box_gap)).children(options));
        div().size_full().child(page).children(self.open_list.as_ref().map(|(_, (popup, _))| popup.clone()))
    }
}

/// Returns whether the value of the option in `row` is typed.
const fn is_typed(row: &OptionRow) -> bool {
    match row.option.option_type {
        ProjectKindOptionType::Text | ProjectKindOptionType::Number => true,
        ProjectKindOptionType::Choice { .. } | ProjectKindOptionType::YesNo => false,
    }
}

/// Returns the arguments that give the option called `name` the value `value`.
fn option_arguments(name: &str, value: impl Into<String>) -> CommandArguments {
    CommandArguments::default().with("name", name).with("value", value)
}

/// Returns `label` for the control with `look`, with the sign beside it.
fn signed(label: SharedString, look: &ControlLook, description: Option<&str>, theme: &Theme, window: &Window) -> Div {
    let text = div().min_w_0().truncate().when(!look.is_enabled, |disabled| disabled.text_color(to_color(theme.colors.text_dim))).child(label);
    sign_line(text, look, description, theme, window)
}

/// Returns `content` of the control with `look` with the round sign beside it, whose tooltip says `description`. Without one there is no sign (NEWPROJ-035).
fn sign_line(content: Div, look: &ControlLook, description: Option<&str>, theme: &Theme, window: &Window) -> Div {
    let sign = description.map(|text| {
        let name = SharedString::from(format!("{}-sign", look.selector));
        let selector = name.to_string();
        div()
            .id(ElementId::Name(name))
            .debug_selector(move || selector)
            .flex_none()
            .tooltip(TooltipView::builder(text.to_owned()))
            .child(icon("message", window))
    });
    div().flex().items_center().gap(to_pixels(theme.metrics.options_check_box_label_gap)).child(content).children(sign)
}
