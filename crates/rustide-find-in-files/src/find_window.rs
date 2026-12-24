//! The [`FindWindow`] type: the window "Find and Replace" (FINDFILES-001 to FINDFILES-007).

use gpui::{AnyView, AnyWindowHandle, App, AppContext as _, Context, Entity, FocusHandle, Focusable, Pixels, SharedString, Subscription, Window, point, px};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, Guarded};
use rustide_text_search::{SearchOption, TextPattern, TextQuery};
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, CLOSE_TOOL_WINDOW, CommandDispatcher, DockingService, EXPRESSIONS_LABEL, ExpressionTarget, MenuChoice, MenuPopup,
    MenuPopupEvent, NewText, SettingsRegistry, SharedSearch, TextField, TextFieldEvent, ToolbarButtonBounds, dialog_text_field_style, shorten_in_middle,
    text_width,
};
use serde_json::{Value, json};

use crate::{
    FIND_WINDOW, FindInFiles,
    chosen_part::ChosenPart,
    file_types::FileTypes,
    find_choice::FindChoice,
    find_commands::{FIND_ALL, FIND_NEXT, FIND_PREVIOUS, REPLACE_ALL, REPLACE_NEXT, SKIP_FILE, STOP},
    find_control::{ControlFocus, FindControl},
    find_page::FindPage,
    places_to_look_in::PlacesToLookIn,
    result_set::ResultSet,
    results_toolbar::title,
    search_choices::SearchChoices,
    window_commands::{CHOICES_ARE_THE_USERS, CHOOSE_FOLDERS, SET_CHOICE},
};

/// The buttons of both pages, with their labels, in the order in which they stand.
pub(crate) const FIRST_BUTTONS: [(CommandId, &str); 3] = [(FIND_PREVIOUS, "Find Previous"), (FIND_NEXT, "Find Next"), (SKIP_FILE, "Skip File")];

/// The buttons in the last row of the page for finding.
const FIND_BUTTONS: &[(CommandId, &str)] = &[(FIND_ALL, "Find All")];

/// The buttons in the last row of the page for replacing.
const REPLACE_BUTTONS: &[(CommandId, &str)] = &[(REPLACE_NEXT, "Replace Next"), (REPLACE_ALL, "Replace All")];

/// The same while a replacement runs (FINDFILES-051).
const REPLACING_BUTTONS: &[(CommandId, &str)] = &[(REPLACE_NEXT, "Replace Next"), (STOP, "Stop Replace")];

/// The label of the button that chooses folders.
pub(crate) const CHOOSE_FOLDERS_LABEL: &str = "...";

/// What tests find the rows of an open list by.
const LIST_ROW_NAME: &str = "find-window-list-row";

/// The most characters of a text that are measured to shorten it for a list.
const MOST_MEASURED: usize = 500;

/// A box of the window with a text and a list of earlier ones.
#[derive(Debug)]
pub(crate) struct TextBox {
    /// The text field in it.
    pub(crate) field: Entity<TextField>,
    /// The text that the field was given last, or that the user typed into it.
    pub(crate) shown_text: String,
    /// Where the box was drawn last.
    pub(crate) bounds: ToolbarButtonBounds,
    /// Where the button "(a)+" beside it was drawn last, if it has one.
    pub(crate) expressions_button: ToolbarButtonBounds,
}

/// Which text in the window is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WrongText {
    /// The search text, the new text or the file types. The search text is marked for them all.
    Search,
    /// The text in the box Look in (FINDFILES-082).
    LookIn,
}

/// A list that is open in the window.
#[derive(Debug)]
pub(crate) struct OpenList {
    /// The control that opened it.
    pub(crate) control: FindControl,
    /// The list.
    pub(crate) popup: AnyView,
    /// The window that it is in.
    pub(crate) window: AnyWindowHandle,
    /// The subscription to its events.
    pub(crate) _subscription: Subscription,
}

/// The window "Find and Replace". What the user has chosen in it belongs to [`FindInFiles`], so that the commands change it without a window; the window draws
/// it and runs the commands.
///
/// The box with the search text has the focus when the window opens. Tab and clicks move it to the other controls (FINDFILES-079).
#[derive(Debug)]
pub(crate) struct FindWindow {
    /// Find in Files.
    service: Entity<FindInFiles>,
    /// The tool windows, which know whether this one floats.
    docking: Entity<DockingService>,
    /// The box with the search text.
    pub(crate) text_box: TextBox,
    /// The box with the new text, which only the page for replacing shows.
    pub(crate) new_text_box: TextBox,
    /// The box that says where to look.
    pub(crate) look_in_box: TextBox,
    /// The box with the file types.
    pub(crate) file_types_box: TextBox,
    /// The focus handles of the other controls.
    pub(crate) control_focus: ControlFocus,
    /// The control that had the focus when the window was drawn last.
    pub(crate) focused: Option<FindControl>,
    /// What the search looks for that [`Self::message`] is about.
    query: Option<Guarded<TextQuery>>,
    /// What is wrong with the search text alone.
    pattern_message: Option<String>,
    /// What is wrong with the texts (FINDFILES-017), and whether that is the one in the box Look in, or `None` when nothing is or when there is no text to
    /// look for.
    pub(crate) message: Option<(String, WrongText)>,
    /// Whether something else than the search text is wrong, also when [`Self::message`] is about that.
    has_other_fault: bool,
    /// The list that is open.
    pub(crate) open_list: Option<OpenList>,
    /// Where the box below Append Results was drawn last.
    pub(crate) append_box: ToolbarButtonBounds,
    /// The subscriptions to Find in Files, the settings that keep the choices, and the box.
    _subscriptions: Vec<Subscription>,
}

impl FindWindow {
    /// Creates the window of `service`.
    pub(crate) fn new(service: &Entity<FindInFiles>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let [text_box, new_text_box, look_in_box, file_types_box] = [(); 4].map(|()| TextBox::new(context));
        let parts = service.read(context).parts.clone();
        let subscriptions = vec![
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::refresh),
            // The box Look in names the folder of the active document, and a round button the block at its caret.
            context.observe(&parts, |this, _, observer_context| this.refresh(observer_context)),
            context.observe(docking, move |_, shown_docking, observer_context| {
                let is_shown = shown_docking.read(observer_context).is_shown(FIND_WINDOW);
                parts.update(observer_context, |shown_parts, parts_context| shown_parts.set_window_shown(is_shown, parts_context));
            }),
            context.subscribe(&text_box.field, |this, _, event, field_context| this.handle_field_event(FindChoice::Text, event, field_context)),
            context.subscribe(&new_text_box.field, |this, _, event, field_context| this.handle_field_event(FindChoice::NewText, event, field_context)),
            context.subscribe(&look_in_box.field, |this, _, event, field_context| this.handle_field_event(FindChoice::LookIn, event, field_context)),
            context.subscribe(&file_types_box.field, |this, _, event, field_context| this.handle_field_event(FindChoice::FileTypes, event, field_context)),
        ];
        let mut window = Self {
            service: service.clone(),
            docking: docking.clone(),
            text_box,
            new_text_box,
            look_in_box,
            file_types_box,
            control_focus: ControlFocus::new(context),
            focused: None,
            query: None,
            pattern_message: None,
            message: None,
            has_other_fault: false,
            open_list: None,
            append_box: ToolbarButtonBounds::default(),
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Returns what the window shows of the choices.
    pub(crate) fn choices(&self, app: &App) -> SearchChoices {
        self.service.read(app).shown_choices(app)
    }

    /// Returns the page that is shown.
    pub(crate) fn page(&self, app: &App) -> FindPage {
        self.service.read(app).page
    }

    /// Returns what the window shows of the new text.
    pub(crate) fn new_text(&self, app: &App) -> NewText {
        self.service.read(app).shown_new_text(app)
    }

    /// Returns the buttons in the last row.
    pub(crate) fn last_buttons(&self, app: &App) -> &'static [(CommandId, &'static str)] {
        match self.page(app) {
            FindPage::Find => FIND_BUTTONS,
            FindPage::Replace if self.service.read(app).is_replacing(app) => REPLACING_BUTTONS,
            FindPage::Replace => REPLACE_BUTTONS,
        }
    }

    /// Returns the command of the default button (FINDFILES-004).
    pub(crate) fn default_command(&self, app: &App) -> CommandId {
        match self.page(app) {
            FindPage::Find => FIND_ALL,
            FindPage::Replace => FIND_NEXT,
        }
    }

    /// Returns the places to look in.
    pub(crate) fn places<'app>(&self, app: &'app App) -> &'app PlacesToLookIn {
        &self.service.read(app).places
    }

    /// Returns the choices that the window shows, from top to bottom: those of the page that fit the place to look in (FINDFILES-010).
    pub(crate) fn shown(&self, app: &App) -> Vec<FindChoice> {
        let (page, look_in) = (self.page(app), self.service.read(app).shown_look_in(app).1.ok());
        FindChoice::ALL.into_iter().filter(|choice| choice.is_on_page(page) && choice.fits(look_in.as_ref())).collect()
    }

    /// Returns the title of the window that results are added to, or nothing while there is none (FINDFILES-073).
    pub(crate) fn append_label(&self, app: &App) -> Guarded<String> {
        self.service.read(app).window_to_append_to(app).map_or_default(|set| title(set.read(app).search.as_ref()))
    }

    /// Returns whether the check box of `choice` is on.
    pub(crate) fn is_on(&self, choice: FindChoice, app: &App) -> bool {
        if choice == FindChoice::AppendResults { self.service.read(app).should_append } else { choice.is_on(&self.choices(app), &self.new_text(app)) }
    }

    /// Returns what the round button of `part` says.
    pub(crate) fn part_label(&self, part: ChosenPart, app: &App) -> SharedString {
        self.service.read(app).parts.read(app).label(part, app).into()
    }

    /// Returns whether `choice` can be changed now. Results are added only to a window that is there, which is chosen only when they are (FINDFILES-073).
    pub(crate) fn is_enabled(&self, choice: FindChoice, app: &App) -> bool {
        let find = self.service.read(app);
        if !matches!(choice, FindChoice::AppendResults | FindChoice::AppendWindow) {
            return true;
        }
        find.window_to_append_to(app).is_some() && (choice == FindChoice::AppendResults || find.should_append)
    }

    /// Returns whether the button that runs `command` is enabled (FINDFILES-004, FINDFILES-017).
    pub(crate) fn can_run(&self, command: CommandId, app: &App) -> bool {
        if matches!(command, STOP | CHOOSE_FOLDERS) { CommandDispatcher::is_enabled(app, command) } else { self.can_search() }
    }

    /// Returns whether there is something to search for.
    fn can_search(&self) -> bool {
        self.message.is_none() && self.query.as_ref().is_some_and(|query| !query.unguarded().text.is_empty())
    }

    /// Selects the whole text, so that typing replaces it (FINDFILES-005).
    pub(crate) fn select_text(&self, context: &mut Context<'_, Self>) {
        self.text_box.field.update(context, TextField::select_all);
    }

    /// Shows the choices as they are now. Checking an expression takes a moment, so it is done only when it changes.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let SearchChoices { query, file_types, .. } = self.choices(context);
        let new_text = (self.page(context) == FindPage::Replace).then(|| self.new_text(context));
        let (look_in_text, look_in) = self.service.read(context).shown_look_in(context);
        self.text_box.show(&query.unguarded().text, context);
        self.text_box.field.update(context, |field, _| field.set_reading_needs(query.needs()));
        self.look_in_box.show(&look_in_text, context);
        self.file_types_box.show(file_types.text(), context);
        if let Some(shown) = &new_text {
            self.new_text_box.show(&shown.text, context);
        }
        if self.query.as_ref() != Some(&query) {
            self.pattern_message = TextPattern::new(query.unguarded()).err().filter(|_| !query.unguarded().text.is_empty());
            self.query = Some(query);
        }
        self.withdraw_list(context);
        let has_file_types = FindChoice::FileTypes.fits(look_in.as_ref().ok());
        let other_fault = new_text.and_then(|shown| shown.check().err()).or_else(|| file_types.check().err().filter(|_| has_file_types));
        self.has_other_fault = other_fault.is_some() || look_in.is_err();
        let wrong_search = self.pattern_message.clone().or(other_fault);
        self.message = wrong_search.map(|message| (message, WrongText::Search)).or_else(|| Some((look_in.err()?, WrongText::LookIn)));
        context.notify();
    }

    /// Closes the open list when the control that it hangs from is not there any more. The box beside that control gets the focus, or the search text when the
    /// box is gone too (FINDFILES-087).
    fn withdraw_list(&mut self, context: &mut Context<'_, Self>) {
        let controls = self.controls(context);
        let Some(withdrawn) = self.open_list.take_if(|open| !controls.contains(&open.control)) else { return };
        let is_of_new_text = withdrawn.control == FindControl::Expressions(ExpressionTarget::NewText) && self.page(context) == FindPage::Replace;
        let remaining = if is_of_new_text { &self.new_text_box } else { &self.text_box };
        let handle = remaining.field.focus_handle(context);
        context.defer(move |app| {
            if withdrawn.window.update(app, |_, window, window_app| window.focus(&handle, window_app)).is_err() {
                tracing::debug!("the window closed before its list");
            }
        });
    }

    /// Reacts to what the user does in the box of `choice` by running the commands that it stands for (AGENTS.md rule 22). They run after the current update.
    fn handle_field_event(&mut self, choice: FindChoice, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed if choice == FindChoice::LookIn => self.look_in_changed(context),
            TextFieldEvent::Changed => {
                let text_box = if choice == FindChoice::NewText {
                    &mut self.new_text_box
                } else if choice == FindChoice::FileTypes {
                    &mut self.file_types_box
                } else {
                    &mut self.text_box
                };
                let text = text_box.take_over(context);
                context.defer(move |app| set_choice(choice, &text, app));
            }
            TextFieldEvent::Submitted(_) => {
                let window = context.entity();
                context.defer(move |app| {
                    let command = window.read(app).default_command(app);
                    Self::press(&window, command, app);
                });
            }
            TextFieldEvent::Cancelled => context.defer(close),
        }
    }

    /// Runs `command`, as its button does, with the texts in the boxes. Find All closes the window too, unless it is docked (FINDFILES-006).
    pub(crate) fn press(window: &Entity<Self>, command: CommandId, app: &mut App) {
        let this = window.read(app);
        if !this.can_run(command, app) {
            return;
        }
        let closes = command == FIND_ALL && this.docking.read(app).layout().is_floating(FIND_WINDOW);
        let text = SharedSearch::with_typed_text(app, &this.choices(app).text(), this.text_box.shown_text.clone());
        let with_text = || CommandArguments::default().with_guarded("text", text.clone());
        let arguments = match command {
            STOP | CHOOSE_FOLDERS => CommandArguments::default(),
            REPLACE_NEXT | REPLACE_ALL => with_text().with("newText", this.new_text_box.shown_text.clone()),
            _ => with_text(),
        };
        let outcome = CommandDispatcher::run(command, &arguments, app);
        if closes && matches!(outcome, CommandOutcome::Started { .. }) {
            close(app);
        }
    }

    /// Returns the controls in the order in which the window shows them, which is also that of Tab.
    pub(crate) fn controls(&self, app: &App) -> Vec<FindControl> {
        let mut controls = Vec::new();
        for choice in self.shown(app) {
            match choice {
                FindChoice::Page => controls.extend(FindPage::ALL.map(FindControl::Page)),
                FindChoice::DocumentPart => controls.extend(ChosenPart::ALL.map(FindControl::Part)),
                FindChoice::LookIn => controls.extend([FindControl::Choice(choice), FindControl::Button(CHOOSE_FOLDERS)]),
                FindChoice::Text | FindChoice::NewText => {
                    controls.push(FindControl::Choice(choice));
                    controls.extend(self.expressions_of(choice, app).map(FindControl::Expressions));
                }
                FindChoice::Option(_)
                | FindChoice::PreserveCase
                | FindChoice::IncludeExternalItems
                | FindChoice::IncludeMiscellaneousFiles
                | FindChoice::IncludeSubfolders
                | FindChoice::FileTypes
                | FindChoice::AppendResults
                | FindChoice::AppendWindow => controls.push(FindControl::Choice(choice)),
            }
        }
        controls.extend(FIRST_BUTTONS.iter().chain(self.last_buttons(app)).map(|(command, _)| FindControl::Button(*command)));
        controls
    }

    /// Returns what the button "(a)+" beside the box of `choice` offers, which is there while regular expressions are on (FINDFILES-016).
    pub(crate) fn expressions_of(&self, choice: FindChoice, app: &App) -> Option<ExpressionTarget> {
        let targets = [(FindChoice::Text, ExpressionTarget::Text), (FindChoice::NewText, ExpressionTarget::NewText)];
        let target = targets.into_iter().find_map(|(known, target)| (known == choice).then_some(target));
        target.filter(|_| self.is_on(FindChoice::Option(SearchOption::UseRegularExpressions), app))
    }

    /// Returns the box with a text that `control` is, if it is one.
    pub(crate) fn text_box_of(&self, control: FindControl) -> Option<&TextBox> {
        let FindControl::Choice(choice) = control else { return None };
        match choice {
            FindChoice::Text => Some(&self.text_box),
            FindChoice::NewText => Some(&self.new_text_box),
            FindChoice::LookIn => Some(&self.look_in_box),
            FindChoice::FileTypes => Some(&self.file_types_box),
            FindChoice::Page
            | FindChoice::Option(_)
            | FindChoice::PreserveCase
            | FindChoice::IncludeExternalItems
            | FindChoice::IncludeMiscellaneousFiles
            | FindChoice::IncludeSubfolders
            | FindChoice::DocumentPart
            | FindChoice::AppendResults
            | FindChoice::AppendWindow => None,
        }
    }

    /// Returns whether `control` does something now.
    pub(crate) fn is_usable(&self, control: FindControl, app: &App) -> bool {
        let (is_implemented, is_enabled) = self.usability(control, app);
        is_implemented && is_enabled
    }

    /// Returns whether `control` is implemented, and whether it is enabled.
    fn usability(&self, control: FindControl, app: &App) -> (bool, bool) {
        match control {
            FindControl::Page(_) | FindControl::Expressions(_) => (true, true),
            FindControl::Choice(choice) => (choice.is_implemented(), self.is_enabled(choice, app)),
            FindControl::Part(part) => (FindChoice::DocumentPart.is_implemented(), self.service.read(app).parts.read(app).is_offered(part)),
            FindControl::Button(command) => (CommandDispatcher::is_implemented(app, command), self.can_run(command, app)),
        }
    }

    /// Opens the list of `choice`: that of the earlier texts or new texts (FINDFILES-003), that of the places to look in (FINDFILES-010), that of the file
    /// types (FINDFILES-019), or that of the windows with results (FINDFILES-073).
    pub(crate) fn open_list(&mut self, choice: FindChoice, window: &mut Window, context: &mut Context<'_, Self>) {
        let opened_from = self.text_box_of(FindControl::Choice(choice)).map_or(&self.append_box, |text_box| &text_box.bounds);
        let Some(bounds) = opened_from.get() else { return };
        // While the user types into Look in, the list shows whole paths as far as the window goes (FINDFILES-082).
        let is_beside_text = choice == FindChoice::LookIn;
        let list_width = if is_beside_text { window.viewport_size().width - bounds.left() } else { bounds.size.width };
        let choices = self.list_choices(choice, list_width, window, context);
        if choices.is_empty() {
            return;
        }
        let origin = point(bounds.left(), bounds.bottom() - px(1.0));
        let popup = context.new(|popup_context| {
            let list = if is_beside_text {
                MenuPopup::beside_text(choices, origin, window, popup_context)
            } else {
                MenuPopup::with_choices(choices, origin, window, popup_context)
            };
            list.of_box(bounds.size.width, LIST_ROW_NAME)
        });
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list =
            Some(OpenList { control: FindControl::Choice(choice), popup: popup.into(), window: window.window_handle(), _subscription: subscription });
        context.notify();
    }

    /// Returns the rows of the list of `choice`, shortened so that the list is as wide as its box, which is `width` wide, and stays inside the window.
    fn list_choices(&self, choice: FindChoice, width: Pixels, window: &Window, app: &App) -> Vec<MenuChoice> {
        let theme = ActiveTheme::of(app);
        let room = MenuPopup::label_room(width, app);
        let row = |value: &str, label: &str, is_checked: bool| {
            let measured: String = label.chars().take(MOST_MEASURED).collect();
            MenuChoice {
                label: shorten_in_middle(&measured, room, |text| text_width(window, &theme, text).into()).into(),
                is_checked,
                command: SET_CHOICE,
                arguments: CommandArguments::default().with("choice", choice.name()).with("value", value),
            }
        };
        let chosen = self.choices(app);
        if choice == FindChoice::FileTypes {
            return FileTypes::rows(app).iter().map(|types| row(types, types, types == chosen.file_types.text())).collect();
        }
        if choice == FindChoice::AppendWindow {
            let find = self.service.read(app);
            let appended_to = find.window_to_append_to(app);
            let of_window = |set: &Entity<ResultSet>| {
                let shown = set.read(app);
                row(&shown.number.to_string(), title(shown.search.as_ref()).unguarded(), appended_to.as_ref() == Some(set))
            };
            return find.open_sets(app).iter().map(of_window).collect();
        }
        if choice != FindChoice::LookIn {
            let earlier = if choice == FindChoice::NewText { NewText::earlier_texts(app) } else { SharedSearch::earlier_texts(app) };
            return earlier.texts().iter().map(|text| row(text, text, false)).collect();
        }
        self.places(app).rows(app).into_iter().map(|(place, label)| row(place.name(), &label, place == chosen.look_in)).collect()
    }

    /// Returns whether a line moves along the lower edge, because something goes on (FINDFILES-031).
    pub(crate) fn has_moving_line(&self, app: &App) -> bool {
        self.service.read(app).is_at_work(app)
    }

    /// Returns what a person sees of the window: the chosen page, the text and what is selected in it, the new text, where the search looks, the file types,
    /// the title of the window that results are added to, the open list, its expressions if it has some (FINDFILES-075), what is wrong with the text, the
    /// control with the focus, and the controls from top to bottom (FINDFILES-062, NOTDONE-006). While the text is kept from whoever reads, it, what is
    /// selected in it and what is wrong with it are null, and `withheld` says so (DEBUGRUN-082).
    pub(crate) fn state(&self, app: &App) -> Value {
        let field = self.text_box.field.read(app);
        let page = self.page(app);
        let withheld = AgentPermissions::check_needs(app, self.choices(app).query.needs()).err();
        let is_told = withheld.is_none();
        let append_label = self.append_label(app);
        let mut state = json!({
            "page": page.name(),
            "text": is_told.then(|| field.text()),
            "selectedText": field.text().get(field.selection()).filter(|_| is_told),
            "newText": (page == FindPage::Replace).then(|| self.new_text_box.field.read(app).text()),
            "lookIn": self.service.read(app).shown_look_in(app).1.ok().map(String::from),
            "lookInText": self.look_in_box.field.read(app).text(),
            "fileTypes": self.file_types_box.field.read(app).text(),
            "appendWindow": AgentPermissions::read(app, &append_label).cloned().unwrap_or_else(|words| words),
            "openList": self.open_list.as_ref().map(|list| list.control.id()),
            "expressions": self.listed_expressions().map(ExpressionTarget::state),
            "message": self.message.as_ref().filter(|_| is_told).map(|(message, _)| message),
            "hasMovingLine": self.has_moving_line(app),
            "focusedControl": self.focused_state(app),
            "controls": self.controls_state(app),
        });
        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
            fields.insert("withheld".to_owned(), words.into());
        }
        state
    }

    /// Returns the control with the focus, while the window can be seen: the one whose list is open, or else the one that has it itself.
    fn focused_state(&self, app: &App) -> Option<&'static str> {
        let with_list = self.open_list.as_ref().map(|list| list.control);
        with_list.or(self.focused).filter(|_| self.docking.read(app).is_shown(FIND_WINDOW)).map(FindControl::id)
    }

    /// Returns whether `control` is implemented, and whether it is enabled, as the state tells it. A button that searches is drawn disabled while the search
    /// text is no expression. Whoever may not read that text learns only whether anything else is wrong (DEBUGRUN-082).
    fn usability_for_reader(&self, control: FindControl, app: &App) -> (bool, bool) {
        let (is_implemented, is_enabled) = self.usability(control, app);
        let searches = matches!(control, FindControl::Button(command) if !matches!(command, STOP | CHOOSE_FOLDERS));
        let is_withheld = searches && AgentPermissions::check_needs(app, self.choices(app).query.needs()).is_err();
        (is_implemented, if is_withheld { !self.has_other_fault } else { is_enabled })
    }

    /// Returns the controls as state, from top to bottom.
    fn controls_state(&self, app: &App) -> Vec<Value> {
        let control_state = |control: FindControl| {
            let (is_implemented, is_enabled) = self.usability_for_reader(control, app);
            let (kind, text): (&str, SharedString) = match control {
                FindControl::Page(page) => ("page", page.label().into()),
                FindControl::Button(command) => ("button", self.button_label(command, app).into()),
                FindControl::Expressions(_) => ("button", EXPRESSIONS_LABEL.into()),
                FindControl::Part(part) => ("radioButton", self.part_label(part, app)),
                FindControl::Choice(choice) if choice.is_check_box() => ("checkBox", choice.label().into()),
                FindControl::Choice(choice @ (FindChoice::LookIn | FindChoice::FileTypes | FindChoice::AppendWindow)) => ("dropDownBox", choice.label().into()),
                FindControl::Choice(choice) => ("textBox", choice.label().into()),
            };
            let mut state = json!({ "kind": kind, "id": control.id(), "text": text, "isImplemented": is_implemented, "isEnabled": is_enabled });
            let is_checked = match control {
                FindControl::Choice(choice) if choice.is_check_box() => Some(self.is_on(choice, app)),
                FindControl::Part(part) => Some(part == self.choices(app).document_part),
                FindControl::Choice(_) | FindControl::Page(_) | FindControl::Expressions(_) | FindControl::Button(_) => None,
            };
            if let Some((fields, is_on)) = state.as_object_mut().zip(is_checked) {
                fields.insert("isChecked".to_owned(), is_on.into());
            }
            state
        };
        self.controls(app).into_iter().map(control_state).collect()
    }

    /// Returns what the button that runs `command` says.
    fn button_label(&self, command: CommandId, app: &App) -> &'static str {
        FIRST_BUTTONS.iter().chain(self.last_buttons(app)).find(|(known, _)| *known == command).map_or(CHOOSE_FOLDERS_LABEL, |(_, label)| *label)
    }
}

impl TextBox {
    /// Creates an empty box. What is in it is the user's, as is the command that takes it over (FINDFILES-064).
    fn new(context: &mut Context<'_, FindWindow>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus().changed_by_user_only(CHOICES_ARE_THE_USERS));
        Self { field, shown_text: String::new(), bounds: ToolbarButtonBounds::default(), expressions_button: ToolbarButtonBounds::default() }
    }

    /// Shows `text` and selects it, unless it is there already.
    fn show(&mut self, text: &str, context: &mut Context<'_, FindWindow>) {
        if self.shown_text == text {
            return;
        }
        text.clone_into(&mut self.shown_text);
        self.field.update(context, |field, field_context| {
            field.set_text(text, field_context);
            field.select_all(field_context);
        });
    }

    /// Takes note of the text that the user typed, and returns it.
    pub(crate) fn take_over(&mut self, app: &App) -> String {
        self.field.read(app).text().clone_into(&mut self.shown_text);
        self.shown_text.clone()
    }
}

impl Focusable for FindWindow {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.text_box.field.focus_handle(app)
    }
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

/// Closes the window.
pub(crate) fn close(app: &mut App) {
    run(CLOSE_TOOL_WINDOW, &of_this_window(), app);
}

/// Returns the arguments that make a docking command act on this window.
fn of_this_window() -> CommandArguments {
    CommandArguments::default().with("toolWindow", FIND_WINDOW.as_str())
}
