//! The [`PlacePageView`] type.

use std::path::Path;

use gpui::{
    App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_platform::is_same_path;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, MenuChoice, TextField, TextFieldEvent, TooltipView, dialog_text_field_style, icon, to_color, to_pixels,
};

use crate::{
    dialog_commands::{CHOOSE_LOCATION, SET_LOCATION, SET_PROJECT_NAME, SET_SAME_DIRECTORY, SET_SOLUTION, SET_SOLUTION_NAME, run_later},
    dialog_form::DialogPage,
    dialog_window::dialog_heading,
    new_project_dialog::NewProjectDialog,
    page_part::{
        ControlLook, NotedPlace, OpenList, box_place, check_row, field_box, kind_line, labelled, list_box, note_place, open_list, problem_row, scroll_to_focus,
    },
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
    /// The open list, if one is, and the box that it belongs to.
    open_list: Option<(ListBox, OpenList)>,
    /// Where the boxes with a list were drawn last.
    list_places: ListPlaces,
    /// Where the parts of the page were drawn last.
    part_places: PartPlaces,
    /// How far the page is scrolled.
    scroll: ScrollHandle,
    /// The subscriptions to the dialog and the three boxes.
    _subscriptions: [Subscription; 4],
}

/// Where the boxes with a list were drawn last.
#[derive(Debug, Clone, Default)]
struct ListPlaces {
    /// The box of the location.
    location: NotedPlace,
    /// The box with a new solution and the open one.
    solution: NotedPlace,
}

/// A box with a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListBox {
    /// That of the location.
    Location,
    /// That with a new solution and the open one.
    Solution,
}

/// Where the parts of the page were drawn last, each with its label and what is wrong with it.
#[derive(Debug, Clone, Default)]
struct PartPlaces {
    /// The project name.
    name: NotedPlace,
    /// The location with its button.
    location: NotedPlace,
    /// The list with a new solution and the open one.
    solution: NotedPlace,
    /// The solution name.
    solution_name: NotedPlace,
    /// The check box.
    same_directory: NotedPlace,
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
            part_places: PartPlaces::default(),
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        view.refresh(context);
        view
    }

    /// Gives the project name the focus, all selected, so that typing replaces it (NEWPROJ-021).
    pub(crate) fn begin(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.scroll.set_offset(Point::default());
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

    /// Scrolls to the part that has the focus (NEWPROJ-107).
    pub(crate) fn scroll_to_focus(&self, window: &Window, app: &App) {
        let fields = [&self.name, &self.location, &self.solution_name].map(|field| field.focus_handle(app));
        let [name, location, solution_name] = &fields;
        let places = &self.part_places;
        let parts = [
            (name, &places.name),
            (location, &places.location),
            (&self.browse_focus, &places.location),
            (&self.solution_focus, &places.solution),
            (solution_name, &places.solution_name),
            (&self.same_directory_focus, &places.same_directory),
        ];
        scroll_to_focus(&self.scroll, parts, window);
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
        let has_solution_box = self.place(context).is_some_and(PlacePage::is_goal_free);
        let is_box_gone = |owner: ListBox| owner == ListBox::Solution && !has_solution_box;
        if !self.dialog.read(context).is_on(DialogPage::Place) || self.open_list.as_ref().is_some_and(|(owner, _)| is_box_gone(*owner)) {
            self.open_list = None;
        }
        let Some(place) = self.place(context) else { return };
        let (name, location, solution_name) = (place.name().to_owned(), place.location(), place.solution_name());
        let is_free = !self.dialog.read(context).is_creating();
        let can_name_solution = is_free && place.can_name_solution();
        self.name.update(context, |field, field_context| {
            if field.text() != name {
                field.set_text(&name, field_context);
                // Nobody has typed this name, so typing replaces it.
                field.select_all(field_context);
            }
            if field.is_enabled() != is_free {
                field.set_enabled(is_free, field_context);
            }
        });
        let others = [(&self.location, Some(location), is_free), (&self.solution_name, solution_name, can_name_solution)];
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
        self.show_list(choices.to_vec(), (ListBox::Solution, self.list_places.solution.get()), window, context);
    }

    /// Opens the list of the locations used before.
    fn show_locations(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(place) = self.place(context) else { return };
        let current = place.location();
        let choice = |location: &String| MenuChoice {
            label: location.clone().into(),
            is_checked: is_same_path(Path::new(location), Path::new(&current)),
            command: SET_LOCATION,
            arguments: CommandArguments::default().with("text", location.clone()),
        };
        let choices = place.locations().iter().map(choice).collect();
        self.show_list(choices, (ListBox::Location, self.list_places.location.get()), window, context);
    }

    /// Opens a list of `choices` below the box `owner` at `place`, unless a project is being created.
    fn show_list(&mut self, choices: Vec<MenuChoice>, (owner, place): (ListBox, Bounds<Pixels>), window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.dialog.read(context).is_creating() {
            let list = open_list(choices, (place, CHOICE_NAME), |this: &mut Self| this.open_list = None, window, context);
            self.open_list = Some((owner, list));
        }
    }

    /// Returns how the control that tests find as `selector` and that `focus` is of looks.
    fn look(&self, selector: &'static str, focus: &FocusHandle, window: &Window, app: &App) -> ControlLook {
        ControlLook { selector: selector.into(), is_focused: focus.is_focused(window), is_enabled: !self.dialog.read(app).is_creating() }
    }

    /// Returns the box of `field`, called `selector`, with `example` while it is empty.
    fn render_field(
        &self,
        field: &Entity<TextField>,
        (selector, example): (&'static str, &'static str),
        is_wrong: bool,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Div {
        let mut look = self.look(selector, &field.focus_handle(context), window, context);
        look.is_enabled = field.read(context).is_enabled();
        field_box(field, example.into(), &look, is_wrong, window, context)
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
        let shown = self.render_field(&self.location, names, place.problems().location.is_some(), window, context);
        let browse = DialogButton::new("...".into(), CHOOSE_LOCATION, CommandArguments::default(), DialogButtonRole::Plain, self.browse_focus.clone())
            .with_size(metrics.project_dialog_browse_width, metrics.dialog_text_box_height)
            .with_selector("project-place-browse")
            .enabled_when(!self.dialog.read(context).is_creating());
        div()
            .flex()
            .gap(to_pixels(metrics.project_dialog_browse_gap))
            .child(box_place(shown.children(arrow).child(note_place(&self.list_places.location)), theme))
            .child(div().id("project-place-browse-place").flex_none().tooltip(TooltipView::builder("Browse")).child(browse))
    }

    /// Returns the list with a new solution and the open one.
    fn render_solution(&self, goal: ProjectGoal, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let look = self.look("project-place-solution", &self.solution_focus, window, context);
        let shown = list_box(goal.label().into(), &look, &self.list_places.solution, window, context);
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
        let look = self.look("project-place-same-directory", &self.same_directory_focus, window, context);
        let row = check_row(SAME_DIRECTORY_LABEL.into(), is_checked, &look, theme)
            .on_click(context.listener(|this, _, _, click_context| this.press_same_directory(click_context)));
        div().flex().child(div().min_w_0().track_focus(&self.same_directory_focus).child(row)).child(note_place(&self.part_places.same_directory))
    }

    /// Returns everything below the heading and the kind.
    fn render_boxes(&self, place: &PlacePage, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let problems = place.problems();
        let wrong = |sentence: &Option<String>, name: &'static str| sentence.as_ref().map(|text| problem_row(name, "error", text, theme, window));
        let name = self.render_field(&self.name, ("project-place-name", "The name of the project"), problems.name.is_some(), window, context);
        let solution = place.is_goal_free().then(|| {
            labelled(div().child("Solution"), self.render_solution(place.goal(), theme, window, context), None, theme)
                .child(note_place(&self.part_places.solution))
        });
        let solution_name = place.solution_name().map(|_| {
            let names = ("project-place-solution-name", "The name of the solution");
            let shown = self.render_field(&self.solution_name, names, problems.solution_name.is_some(), window, context);
            labelled(div().child("Solution name"), box_place(shown, theme), wrong(&problems.solution_name, "project-place-solution-name-problem"), theme)
                .child(note_place(&self.part_places.solution_name))
        });
        let same_directory = place.is_same_directory().map(|is_checked| self.render_same_directory(is_checked, theme, window, context));
        let folder = place.folder().map(|folder| {
            let line = div().debug_selector(|| "project-place-folder".to_owned()).child(format!("The project is created in {folder}"));
            let in_the_way = problems
                .folder
                .as_ref()
                .map(|text| problem_row("project-place-folder-problem", "warning", text, theme, window).text_color(to_color(theme.colors.text_primary)));
            div()
                .flex()
                .flex_col()
                .pt(to_pixels(theme.metrics.project_dialog_box_gap))
                .gap(to_pixels(theme.metrics.project_dialog_label_gap))
                .child(line)
                .children(in_the_way)
        });
        let location = self.render_location(place, theme, window, context);
        let places = &self.part_places;
        div()
            .flex()
            .flex_col()
            .gap(to_pixels(theme.metrics.project_dialog_box_gap))
            .child(
                labelled(div().child("Project name"), box_place(name, theme), wrong(&problems.name, "project-place-name-problem"), theme)
                    .child(note_place(&places.name)),
            )
            .child(
                labelled(div().child("Location"), location, wrong(&problems.location, "project-place-location-problem"), theme)
                    .child(note_place(&places.location)),
            )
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
            .track_scroll(&self.scroll)
            .child(dialog_heading(heading, &theme))
            .child(div().pt(gap).pb(gap).child(kind_line(self.dialog.read(context).selected_kind(), "project-place-kind", &theme)))
            .children(boxes);
        div().size_full().child(page).children(self.open_list.as_ref().map(|(_, (popup, _))| popup.clone()))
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
