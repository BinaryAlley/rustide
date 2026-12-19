//! The [`FindWindow`] type: the window "Find and Replace" (FINDFILES-001 to FINDFILES-007).

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, Pixels, Subscription, Window, point, px};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_text_search::{TextPattern, TextQuery};
use rustide_user_interface::{
    ActiveTheme, CLOSE_TOOL_WINDOW, CommandDispatcher, DockingService, MenuChoice, MenuPopup, MenuPopupEvent, SettingsRegistry, SharedSearch, TextField,
    TextFieldEvent, ToolbarButtonBounds, dialog_text_field_style, shorten_in_middle, text_width, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    FIND_WINDOW, FindInFiles,
    find_choice::FindChoice,
    find_commands::{FIND_ALL, FIND_NEXT, FIND_PREVIOUS, SKIP_FILE},
    search_choices::SearchChoices,
    window_commands::{CHOOSE_FOLDERS, REPLACE_IN_FILES, SET_CHOICE},
};

/// The buttons that search, with their labels, in the order in which they stand. The last one is the default button and has a row of its own.
pub(crate) const SEARCH_BUTTONS: [(CommandId, &str); 4] =
    [(FIND_PREVIOUS, "Find Previous"), (FIND_NEXT, "Find Next"), (SKIP_FILE, "Skip File"), (FIND_ALL, "Find All")];

/// The label of the button that chooses folders.
pub(crate) const CHOOSE_FOLDERS_LABEL: &str = "...";

/// The label of the page for finding.
pub(crate) const FIND_PAGE: &str = "Find in Files";

/// The label of the page for replacing.
pub(crate) const REPLACE_PAGE: &str = "Replace in Files";

/// What tests find the rows of an open list by.
const LIST_ROW_NAME: &str = "find-window-list-row";

/// The most characters of a text that are measured to shorten it for a list.
const MOST_MEASURED: usize = 500;

/// The window "Find and Replace". What the user has chosen in it belongs to [`FindInFiles`], so that the commands change it without a window; the window draws
/// it and runs the commands.
///
/// The box with the text has the focus whenever the window has: it is what keys are for, and nothing else in the window takes them.
#[derive(Debug)]
pub(crate) struct FindWindow {
    /// Find in Files.
    service: Entity<FindInFiles>,
    /// The tool windows, which know whether this one floats.
    docking: Entity<DockingService>,
    /// The box with the search text.
    pub(crate) field: Entity<TextField>,
    /// The focus handles that the buttons ask for. They never get the focus.
    pub(crate) button_focus: FocusHandle,
    /// What the search looks for that [`Self::message`] is about.
    query: Option<TextQuery>,
    /// What is wrong with the text (FINDFILES-017), or `None` when nothing is or when there is no text.
    pub(crate) message: Option<String>,
    /// The text that the box was given last, or that the user typed into it.
    shown_text: String,
    /// The list that is open, whose it is, and the subscription to its events.
    pub(crate) open_list: Option<(FindChoice, Entity<MenuPopup>, Subscription)>,
    /// Where the box with the text was drawn last.
    pub(crate) text_box: ToolbarButtonBounds,
    /// Where the box Look in was drawn last.
    pub(crate) look_in_box: ToolbarButtonBounds,
    /// The subscriptions to Find in Files, the settings that keep the choices, and the box.
    _subscriptions: Vec<Subscription>,
}

impl FindWindow {
    /// Creates the window of `service`.
    pub(crate) fn new(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context));
        let subscriptions = vec![
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::refresh),
            context.subscribe(&field, Self::handle_field_event),
        ];
        let mut window = Self {
            service: service.clone(),
            docking: docking.clone(),
            field,
            button_focus: context.focus_handle(),
            query: None,
            message: None,
            shown_text: String::new(),
            open_list: None,
            text_box: ToolbarButtonBounds::default(),
            look_in_box: ToolbarButtonBounds::default(),
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Returns what the window shows of the choices.
    pub(crate) fn choices(&self, app: &App) -> SearchChoices {
        self.service.read(app).shown_choices(app)
    }

    /// Returns what the box Look in shows.
    pub(crate) fn look_in_label(&self, app: &App) -> String {
        self.service.read(app).places.label(self.choices(app).look_in, app)
    }

    /// Returns whether the buttons that search are enabled (FINDFILES-004, FINDFILES-017).
    pub(crate) fn can_search(&self) -> bool {
        self.message.is_none() && self.query.as_ref().is_some_and(|query| !query.text.is_empty())
    }

    /// Selects the whole text, so that typing replaces it (FINDFILES-005).
    pub(crate) fn select_text(&self, context: &mut Context<'_, Self>) {
        self.field.update(context, TextField::select_all);
    }

    /// Shows the choices as they are now. Checking an expression takes a moment, so it is done only when it changes.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let query = self.choices(context).query;
        if query.text != self.shown_text {
            self.shown_text.clone_from(&query.text);
            self.field.update(context, |field, field_context| {
                field.set_text(&query.text, field_context);
                field.select_all(field_context);
            });
        }
        if self.query.as_ref() != Some(&query) {
            self.message = TextPattern::new(&query).err().filter(|_| !query.text.is_empty());
            self.query = Some(query);
        }
        context.notify();
    }

    /// Reacts to what the user does in the box by running the commands that it stands for (AGENTS.md rule 22). They run after the current update.
    fn handle_field_event(&mut self, _: Entity<TextField>, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => {
                self.shown_text = self.field.read(context).text().to_owned();
                let text = self.shown_text.clone();
                context.defer(move |app| set_choice(FindChoice::Text, &text, app));
            }
            TextFieldEvent::Submitted(_) => {
                let window = context.entity();
                context.defer(move |app| Self::search(&window, FIND_ALL, app));
            }
            TextFieldEvent::Cancelled => context.defer(|app| run(CLOSE_TOOL_WINDOW, &of_this_window(), app)),
        }
    }

    /// Runs `command`, which searches, with the text in the box. Find All closes the window too, unless it is docked (FINDFILES-006).
    pub(crate) fn search(window: &Entity<Self>, command: CommandId, app: &mut App) {
        let this = window.read(app);
        if !this.can_search() {
            return;
        }
        let closes = command == FIND_ALL && this.docking.read(app).layout().is_floating(FIND_WINDOW);
        let arguments = CommandArguments::default().with("text", this.shown_text.clone());
        let outcome = CommandDispatcher::run(command, &arguments, app);
        if closes && matches!(outcome, CommandOutcome::Started { .. }) {
            run(CLOSE_TOOL_WINDOW, &of_this_window(), app);
        }
    }

    /// Opens the list of `choice`: that of the earlier texts (FINDFILES-003), or that of the places to look in (FINDFILES-010).
    pub(crate) fn open_list(&mut self, choice: FindChoice, window: &mut Window, context: &mut Context<'_, Self>) {
        let bounds = if choice == FindChoice::LookIn { self.look_in_box.get() } else { self.text_box.get() };
        let Some(bounds) = bounds else { return };
        let choices = self.list_choices(choice, bounds.size.width, window, context);
        if choices.is_empty() {
            return;
        }
        let origin = point(bounds.left(), bounds.bottom() - px(1.0));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context).of_box(bounds.size.width, LIST_ROW_NAME));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((choice, popup, subscription));
        context.notify();
    }

    /// Returns the rows of the list of `choice`, shortened so that the list is about as wide as its box, which is `width` wide.
    fn list_choices(&self, choice: FindChoice, width: Pixels, window: &Window, app: &App) -> Vec<MenuChoice> {
        let theme = ActiveTheme::of(app);
        // The label column begins after the one for check marks.
        let room = f32::from(width - to_pixels(theme.metrics.find_label_width)).max(0.0);
        let row = |value: &str, label: &str, is_checked: bool| {
            let measured: String = label.chars().take(MOST_MEASURED).collect();
            MenuChoice {
                label: shorten_in_middle(&measured, room, |text| text_width(window, &theme, text).into()).into(),
                is_checked,
                command: SET_CHOICE,
                arguments: CommandArguments::default().with("choice", choice.name()).with("value", value),
            }
        };
        if choice != FindChoice::LookIn {
            return SharedSearch::earlier_texts(app).texts().iter().map(|text| row(text, text, false)).collect();
        }
        let (places, chosen) = (&self.service.read(app).places, self.choices(app).look_in);
        places.available(app).into_iter().map(|place| row(place.name(), &places.label(place, app), place == chosen)).collect()
    }

    /// Returns what a person sees of the window: the chosen page, the text and what is selected in it, where the search looks, the open list, what is wrong
    /// with the text, and the controls from top to bottom (FINDFILES-062, NOTDONE-006).
    pub(crate) fn state(&self, app: &App) -> Value {
        let field = self.field.read(app);
        json!({
            "page": "find",
            "text": field.text(),
            "selectedText": field.text().get(field.selection()),
            "lookIn": self.choices(app).look_in.name(),
            "openList": self.open_list.as_ref().map(|(choice, ..)| choice.name()),
            "message": self.message,
            "controls": self.controls_state(app),
        })
    }

    /// Returns the controls as state, from top to bottom.
    fn controls_state(&self, app: &App) -> Value {
        let query = self.choices(app).query;
        let page = |id: &str, label: &str, is_implemented: bool| control_state("page", (id, label), is_implemented, true);
        let button = |command: CommandId, label: &str, is_enabled: bool| {
            control_state("button", (command.as_str(), label), CommandDispatcher::is_implemented(app, command), is_enabled)
        };
        let mut controls = vec![page("find", FIND_PAGE, true), page("replace", REPLACE_PAGE, CommandDispatcher::is_implemented(app, REPLACE_IN_FILES))];
        for choice in FindChoice::ALL {
            let names = (choice.name(), choice.label());
            let control = |kind| control_state(kind, names, choice.is_implemented(), true);
            match choice {
                FindChoice::Text => controls.push(control("textBox")),
                FindChoice::LookIn => {
                    controls.push(control("dropDownBox"));
                    controls.push(button(CHOOSE_FOLDERS, CHOOSE_FOLDERS_LABEL, CommandDispatcher::is_enabled(app, CHOOSE_FOLDERS)));
                }
                FindChoice::FileTypes => controls.push(control("dropDownBox")),
                FindChoice::Option(_) | FindChoice::IncludeExternalItems | FindChoice::IncludeMiscellaneousFiles | FindChoice::AppendResults => {
                    let mut check_box = control("checkBox");
                    if let Some(fields) = check_box.as_object_mut() {
                        fields.insert("isChecked".to_owned(), choice.is_on(&query).into());
                    }
                    controls.push(check_box);
                }
            }
        }
        controls.extend(SEARCH_BUTTONS.map(|(command, label)| button(command, label, self.can_search())));
        Value::Array(controls)
    }
}

impl Focusable for FindWindow {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.field.focus_handle(app)
    }
}

/// Returns a control of the kind `kind` as state.
fn control_state(kind: &str, (id, text): (&str, &str), is_implemented: bool, is_enabled: bool) -> Value {
    json!({ "kind": kind, "id": id, "text": text, "isImplemented": is_implemented, "isEnabled": is_enabled })
}

/// Changes `choice` to `value` by its command.
pub(crate) fn set_choice(choice: FindChoice, value: &str, app: &mut App) {
    run(SET_CHOICE, &CommandArguments::default().with("choice", choice.name()).with("value", value), app);
}

/// Runs `command` with `arguments`, as a control of the window does.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Find and Replace");
}

/// Returns the arguments that make a docking command act on this window.
fn of_this_window() -> CommandArguments {
    CommandArguments::default().with("toolWindow", FIND_WINDOW.as_str())
}
