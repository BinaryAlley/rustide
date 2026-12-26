//! The [`PlacePageView`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, point,
    prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, MenuChoice, MenuPopup, MenuPopupEvent, TextField, TextFieldEvent, TooltipView, dialog_drop_down_box,
    dialog_text_box, dialog_text_field_style, icon, outlined_check_box, to_color, to_pixels,
};

use crate::{
    dialog_commands::{CHOOSE_LOCATION, SET_LOCATION, SET_PROJECT_NAME, SET_SAME_DIRECTORY, SET_SOLUTION, SET_SOLUTION_NAME, run_later},
    dialog_form::DialogPage,
    dialog_window::dialog_heading,
    kind_card::kind_label,
    new_project_dialog::NewProjectDialog,
    place_page::{PlacePage, ProjectGoal},
};

/// What tests find the rows of an open list as, with their index behind it.
const CHOICE_NAME: &str = "project-place-choice";

/// The label of the check box.
const SAME_DIRECTORY_LABEL: &str = "Place solution and project in the same directory";

/// The second page of the dialog as its window shows it. It changes the dialog only with commands (NEWPROJ-020 to NEWPROJ-029).
#[derive(Debug)]
pub(crate) struct PlacePageView {
    /// The dialog.
    dialog: Entity<NewProjectDialog>,
    /// The box of the project name.
    name: Entity<TextField>,
    /// The box of the location.
    location: Entity<TextField>,
    /// The box of the solution name.
    solution_name: Entity<TextField>,
    /// The focus of the button that asks for a folder.
    browse_focus: FocusHandle,
    /// The focus of the list with a new solution and the open one.
    solution_focus: FocusHandle,
    /// The focus of the check box.
    same_directory_focus: FocusHandle,
    /// The open list, if one is.
    open_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the boxes with a list were drawn last.
    list_places: ListPlaces,
    /// The subscriptions to the dialog and the three boxes.
    _subscriptions: [Subscription; 4],
}

/// Where the boxes with a list were drawn last.
#[derive(Debug, Clone, Default)]
struct ListPlaces {
    /// The box of the location.
    location: Rc<Cell<Bounds<Pixels>>>,
    /// The box with a new solution and the open one.
    solution: Rc<Cell<Bounds<Pixels>>>,
}

impl PlacePageView {
    /// Creates the page of `dialog`.
    pub(crate) fn new(dialog: Entity<NewProjectDialog>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let [name, location, solution_name] = [(); 3].map(|()| context.new(|field_context| TextField::new("", style, field_context).for_user_only()));
        let subscriptions = [
            context.observe(&dialog, |this, _, dialog_context| this.refresh(dialog_context)),
            follow_field(&name, SET_PROJECT_NAME, |place| Some(place.name().to_owned()), context),
            follow_field(&location, SET_LOCATION, |place| Some(place.location()), context),
            follow_field(&solution_name, SET_SOLUTION_NAME, PlacePage::solution_name, context),
        ];
        let mut view = Self {
            dialog,
            name,
            location,
            solution_name,
            browse_focus: context.focus_handle(),
            solution_focus: context.focus_handle(),
            same_directory_focus: context.focus_handle(),
            open_list: None,
            list_places: ListPlaces::default(),
            _subscriptions: subscriptions,
        };
        view.refresh(context);
        view
    }

    /// Gives the project name the focus, all selected, so that typing replaces it (NEWPROJ-021).
    pub(crate) fn begin(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        window.focus(&self.name.focus_handle(context), context);
        self.name.update(context, TextField::select_all);
    }

    /// Returns the focus of each control that is shown and can be used, in the order of Tab (NEWPROJ-107).
    pub(crate) fn controls(&self, app: &App) -> Vec<FocusHandle> {
        let Some(place) = self.place(app) else { return Vec::new() };
        let solution = place.is_goal_free().then(|| self.solution_focus.clone());
        let solution_name = place.can_name_solution().then(|| self.solution_name.focus_handle(app));
        let same_directory = place.is_same_directory().map(|_| self.same_directory_focus.clone());
        let first = [self.name.focus_handle(app), self.location.focus_handle(app), self.browse_focus.clone()];
        first.into_iter().chain(solution).chain(solution_name).chain(same_directory).collect()
    }

    /// Returns whether a list is open, which gets the keys then.
    pub(crate) const fn has_open_list(&self) -> bool {
        self.open_list.is_some()
    }

    /// Does what the key of `event` says to the control that has the focus, and returns whether it says something to it.
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        if event.keystroke.modifiers.modified() {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if self.browse_focus.is_focused(window) && ["space", "enter"].contains(&key) {
            if !event.is_held {
                run_later(CHOOSE_LOCATION, CommandArguments::default(), context);
            }
            return true;
        }
        if self.same_directory_focus.is_focused(window) && key == "space" {
            if !event.is_held {
                self.press_same_directory(context);
            }
            return true;
        }
        if self.solution_focus.is_focused(window) && ["space", "down"].contains(&key) {
            self.show_solutions(window, context);
            return true;
        }
        let has_locations = self.place(context).is_some_and(|place| !place.locations().is_empty());
        let is_for_locations = key == "down" && has_locations && self.location.focus_handle(context).is_focused(window);
        if is_for_locations {
            self.show_locations(window, context);
        }
        is_for_locations
    }

    /// Returns the page while it is shown.
    fn place<'app>(&self, app: &'app App) -> Option<&'app PlacePage> {
        self.dialog.read(app).form().filter(|form| form.page == DialogPage::Place).map(|form| &form.place)
    }

    /// Shows the page as it is now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(place) = self.place(context) else { return };
        let (name, location, solution_name) = (place.name().to_owned(), place.location(), place.solution_name());
        let can_name_solution = place.can_name_solution();
        self.name.update(context, |field, field_context| {
            if field.text() != name {
                field.set_text(&name, field_context);
                // Nobody has typed this name, so typing replaces it.
                field.select_all(field_context);
            }
        });
        let others = [(&self.location, Some(location), true), (&self.solution_name, solution_name, can_name_solution)];
        for (field, text, can_type) in others {
            field.update(context, |shown, field_context| {
                if let Some(text) = text.filter(|text| shown.text() != text) {
                    shown.set_text(&text, field_context);
                }
                if shown.is_enabled() != can_type {
                    shown.set_enabled(can_type, field_context);
                }
            });
        }
    }

    /// Checks the check box, or takes the mark away.
    fn press_same_directory(&self, context: &mut Context<'_, Self>) {
        if let Some(is_checked) = self.place(context).and_then(PlacePage::is_same_directory) {
            run_later(SET_SAME_DIRECTORY, CommandArguments::default().with("value", if is_checked { "false" } else { "true" }), context);
        }
    }

    /// Opens the list with a new solution and the open one.
    fn show_solutions(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(chosen) = self.place(context).map(PlacePage::goal) else { return };
        let choices = ProjectGoal::ALL.map(|goal| MenuChoice {
            label: goal.label().into(),
            is_checked: goal == chosen,
            command: SET_SOLUTION,
            arguments: CommandArguments::default().with("solution", goal.word()),
        });
        self.show_list(choices.to_vec(), self.list_places.solution.get(), window, context);
    }

    /// Opens the list of the locations used before.
    fn show_locations(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(place) = self.place(context) else { return };
        let current = place.location();
        let choice = |location: &String| MenuChoice {
            label: location.clone().into(),
            is_checked: *location == current,
            command: SET_LOCATION,
            arguments: CommandArguments::default().with("text", location.clone()),
        };
        let choices = place.locations().iter().map(choice).collect();
        self.show_list(choices, self.list_places.location.get(), window, context);
    }

    /// Opens a list of `choices` below the box at `place`.
    fn show_list(&mut self, choices: Vec<MenuChoice>, place: Bounds<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let origin = point(place.left(), place.bottom() - px(1.0));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(place.size.width, CHOICE_NAME));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((popup, subscription));
        context.notify();
    }

    /// Returns the name of the kind with its labels.
    fn render_kind(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let row = self.dialog.read(context).selected_kind();
        let gap = to_pixels(theme.metrics.project_kind_label_gap);
        let name = row.map_or_default(|row| row.kind.name.clone());
        let labels: Vec<Div> = row.map_or_else(Vec::new, |row| row.labels().map(|label| kind_label(label.to_owned(), theme)).collect());
        div()
            .debug_selector(|| "project-place-kind".to_owned())
            .flex()
            .items_center()
            .gap(gap)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(to_pixels(theme.fonts.dialog_subheading_size))
                    .line_height(to_pixels(theme.metrics.project_dialog_subheading_height))
                    .child(name),
            )
            .children(labels)
    }

    /// Returns the box of the location with the button beside it.
    fn render_location(&self, place: &PlacePage, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let names = ("project-place-location", "The folder for the project");
        let arrow = (!place.locations().is_empty()).then(|| {
            div()
                .id("project-place-locations")
                .debug_selector(|| "project-place-locations".to_owned())
                .flex_none()
                .child(icon("dropdown-arrow", window))
                .on_mouse_down(
                    MouseButton::Left,
                    context.listener(|this, _, press_window, press_context| {
                        press_window.focus(&this.location.focus_handle(press_context), press_context);
                        press_window.prevent_default();
                        this.show_locations(press_window, press_context);
                    }),
                )
        });
        let shown = render_field(&self.location, names, place.problems().location.is_some(), window, context);
        let browse = DialogButton::new("...".into(), CHOOSE_LOCATION, CommandArguments::default(), DialogButtonRole::Plain, self.browse_focus.clone())
            .with_size(metrics.project_dialog_browse_width, metrics.dialog_text_box_height)
            .with_selector("project-place-browse");
        div()
            .flex()
            .gap(to_pixels(metrics.project_dialog_browse_gap))
            .child(box_place(shown.children(arrow).child(note_place(&self.list_places.location)), theme))
            .child(div().id("project-place-browse-place").flex_none().tooltip(TooltipView::builder("Browse")).child(browse))
    }

    /// Returns the list with a new solution and the open one.
    fn render_solution(&self, goal: ProjectGoal, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let is_focused = self.solution_focus.is_focused(window);
        let shown = dialog_drop_down_box(goal.label().into(), true, window, context)
            .debug_selector(|| "project-place-solution".to_owned())
            .when(is_focused, |focused| focused.border_color(to_color(theme.colors.focus_outline)))
            .child(note_place(&self.list_places.solution));
        box_place(shown, theme).track_focus(&self.solution_focus).on_mouse_down(
            MouseButton::Left,
            context.listener(|this, _, press_window, press_context| {
                // The list takes the focus from the box, which gets it back when the list closes.
                press_window.focus(&this.solution_focus, press_context);
                press_window.prevent_default();
                this.show_solutions(press_window, press_context);
            }),
        )
    }

    /// Returns the check box with its label.
    fn render_same_directory(&self, is_checked: bool, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = "project-place-same-directory";
        let size = (metrics.options_check_box_size, metrics.options_check_box_size);
        let square = outlined_check_box(is_checked, name, size, colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        let outline = if self.same_directory_focus.is_focused(window) { to_color(colors.focus_outline) } else { transparent_black() };
        let row = div()
            .id(name)
            .debug_selector(move || name.to_owned())
            .flex()
            .items_center()
            .gap(to_pixels(metrics.options_check_box_label_gap))
            .child(square)
            .child(div().border_1().border_color(outline).child(SAME_DIRECTORY_LABEL))
            .on_click(context.listener(|this, _, _, click_context| this.press_same_directory(click_context)));
        div().flex().child(div().flex_none().track_focus(&self.same_directory_focus).child(row))
    }

    /// Returns everything below the heading and the kind.
    fn render_boxes(&self, place: &PlacePage, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let problems = place.problems();
        let wrong = |sentence: &Option<String>, name: &'static str| sentence.as_ref().map(|text| problem_row((name, "error"), text, theme, window));
        let name = render_field(&self.name, ("project-place-name", "The name of the project"), problems.name.is_some(), window, context);
        let solution = place.is_goal_free().then(|| labelled("Solution", self.render_solution(place.goal(), theme, window, context), None, theme));
        let solution_name = place.solution_name().map(|_| {
            let names = ("project-place-solution-name", "The name of the solution");
            let shown = render_field(&self.solution_name, names, problems.solution_name.is_some(), window, context);
            labelled("Solution name", box_place(shown, theme), wrong(&problems.solution_name, "project-place-solution-name-problem"), theme)
        });
        let same_directory = place.is_same_directory().map(|is_checked| self.render_same_directory(is_checked, theme, window, context));
        let folder = place.folder().map(|folder| {
            let line = div().debug_selector(|| "project-place-folder".to_owned()).child(format!("The project is created in {folder}"));
            let in_the_way = problems
                .folder
                .as_ref()
                .map(|text| problem_row(("project-place-folder-problem", "warning"), text, theme, window).text_color(to_color(theme.colors.text_primary)));
            div()
                .flex()
                .flex_col()
                .pt(to_pixels(theme.metrics.project_dialog_box_gap))
                .gap(to_pixels(theme.metrics.project_dialog_label_gap))
                .child(line)
                .children(in_the_way)
        });
        let location = self.render_location(place, theme, window, context);
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(theme.metrics.project_dialog_box_gap))
            .child(labelled("Project name", box_place(name, theme), wrong(&problems.name, "project-place-name-problem"), theme))
            .child(labelled("Location", location, wrong(&problems.location, "project-place-location-problem"), theme))
            .children(solution)
            .children(solution_name)
            .children(same_directory)
            .children(folder)
    }
}

impl Render for PlacePageView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let gap = to_pixels(theme.metrics.project_dialog_filter_gap);
        let heading = self.dialog.read(context).form().map_or("", |form| form.heading());
        let boxes = self.place(context).map(|place| self.render_boxes(place, &theme, window, context));
        let page = div()
            .id("project-place-page")
            .size_full()
            .overflow_y_scroll()
            .child(dialog_heading(heading, &theme))
            .child(div().pt(gap).pb(gap).child(self.render_kind(&theme, context)))
            .children(boxes);
        div().size_full().child(page).children(self.open_list.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Runs `command` with what is typed into `field`, whose text `text_of` finds on the page.
fn follow_field(
    field: &Entity<TextField>,
    command: CommandId,
    text_of: fn(&PlacePage) -> Option<String>,
    context: &mut Context<'_, PlacePageView>,
) -> Subscription {
    context.subscribe(field, move |this, changed, event: &TextFieldEvent, field_context| match event {
        TextFieldEvent::Changed => {
            let text = changed.read(field_context).text().to_owned();
            if this.place(field_context).and_then(text_of).is_some_and(|known| known != text) {
                run_later(command, CommandArguments::default().with("text", text), field_context);
            }
        }
        TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
    })
}

/// Returns the box of `field`, called `selector`, with `example` while it is empty.
fn render_field(field: &Entity<TextField>, (selector, example): (&'static str, &'static str), is_wrong: bool, window: &Window, app: &App) -> Div {
    let theme = ActiveTheme::of(app);
    dialog_text_box(field, example.into(), window, app)
        .debug_selector(move || selector.to_owned())
        .when(!field.read(app).is_enabled(), |disabled| disabled.text_color(to_color(theme.colors.text_dim)))
        .when(is_wrong, |wrong| wrong.border_color(to_color(theme.colors.project_dialog_wrong_box)))
}

/// Returns `content` below `label`, with the sentence `problem` below it if something is wrong.
fn labelled(label: &'static str, content: Div, problem: Option<Div>, theme: &Theme) -> Div {
    div().flex().flex_col().gap(to_pixels(theme.metrics.project_dialog_label_gap)).child(label).child(content).children(problem)
}

/// Returns `shown` as wide as the boxes of the page are.
fn box_place(shown: Div, theme: &Theme) -> Div {
    div().flex_none().w(to_pixels(theme.metrics.project_dialog_box_width)).child(shown)
}

/// Returns the row called `name` that says `sentence` behind the sign `glyph`.
fn problem_row((name, glyph): (&'static str, &'static str), sentence: &str, theme: &Theme, window: &Window) -> Div {
    div()
        .debug_selector(move || name.to_owned())
        .flex()
        .gap(to_pixels(theme.metrics.project_kind_label_gap))
        .text_color(to_color(theme.colors.project_dialog_wrong_box))
        .child(div().flex_none().child(icon(glyph, window)))
        .child(div().flex_1().min_w_0().child(SharedString::from(sentence.to_owned())))
}

/// Returns what notes in `noted` where the element around it is drawn.
fn note_place(noted: &Rc<Cell<Bounds<Pixels>>>) -> AnyElement {
    let noted = Rc::clone(noted);
    canvas(move |bounds, _, _| noted.set(bounds), |_, (), _, _| {}).absolute().inset_0().into_any_element()
}
