//! Registering Quick Find, and the [`QuickFind`] type.

use std::{collections::BTreeMap, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, SharedString, Subscription};
use rustide_commands::{CommandError, CommandId};
use rustide_text_search::SearchOption;
use rustide_user_interface::{
    AgentPermissions, DocumentEntry, DocumentWell, DocumentWellEvent, ExpressionTarget, FileSearches, GroupPlace, NewText, OptionsEntry, OptionsItem,
    OptionsPage, OptionsSetting, RegistrationError, SettingsRegistry, SharedSearch, SolutionService, StateRegistry, StatusMessage, ToolWindowText,
    register_options_page,
};
use serde_json::{Map, Value, json};

use crate::{
    box_control::BoxControl,
    box_look::{BoxLook, ReplaceLook},
    box_place::BoxPlace,
    document_search::DocumentSearch,
    file_operation::FileOperation,
    find_commands::{is_for_an_agent, register_find_commands},
    incremental_commands::handle_keys,
    incremental_search::IncrementalEnd,
    last_step::LastStep,
    ongoing_work::BoxUsed,
    quick_find_settings::{LIMIT_TO_SELECTION, box_width, register_settings},
    search_step::StepDirection,
    searched_text::SearchedText,
    wider_search::{follow_end, stop_outdated_steps},
};

/// The name of the setting of Find in Files that keeps the results of every search, which the page of both shows (QUICKFIND-040).
const KEEP_RESULTS_BY_DEFAULT: &str = "find-in-files.keep-results-by-default";

/// The state of the boxes (QUICKFIND-042).
const BOXES_STATE: &str = "quick-find.boxes";

/// The state of the incremental search (QUICKFIND-037).
const INCREMENTAL_STATE: &str = "quick-find.incremental-search";

/// Quick Find (specs/search/quick-find.md): the search in each text that was searched.
#[derive(Debug)]
pub(crate) struct QuickFind {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The search in each text. A text gets one when its box opens for the first time or something is looked for in it.
    searches: BTreeMap<SearchedText, Entity<DocumentSearch>>,
    /// The number of the last operation.
    last_operation: u64,
    /// The place that the user chose last, with which the next box begins (QUICKFIND-030).
    last_place: BoxPlace,
    /// What Find in Files does for the boxes now.
    pub(crate) file_operations: Vec<FileOperation>,
    /// The tool window whose box was used last, if no document has come to the front since. The number in the status bar is about its text (QUICKFIND-013).
    used_tool_window: Option<SearchedText>,
    /// Notice when a document or the solution is closed.
    _subscriptions: Vec<Subscription>,
}

impl QuickFind {
    /// Creates Quick Find for the open `documents`.
    fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.subscribe(documents, |this, _, event, well_context| match event {
            DocumentWellEvent::Closed(path) => {
                this.searches.retain(|text, _| text.path() != Some(path));
                this.used_tool_window = this.used_tool_window.take().filter(|used| this.searches.contains_key(used));
                this.show_number(well_context);
                stop_outdated_steps(&well_context.entity(), well_context);
            }
            DocumentWellEvent::Activated(path) => {
                // Typing goes on in that document now.
                let search = this.incremental_search(well_context);
                if let Some(left) = search.filter(|running| running.read(well_context).text.path() != Some(path)) {
                    left.update(well_context, |running, search_context| running.end_incremental(IncrementalEnd::Other, search_context));
                }
                this.used_tool_window = None;
                this.show_number(well_context);
            }
            DocumentWellEvent::PathChanged { from, to } => {
                if let Some(search) = this.searches.remove(&SearchedText::Document(from.clone())) {
                    let text = SearchedText::Document(to.clone());
                    search.update(well_context, |moved, _| moved.text = text.clone());
                    this.searches.insert(text, search);
                }
            }
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::ChangedOnDisk(_) => {}
        });
        let solution = SolutionService::main(context).map(|service| {
            context.observe(&service, |this: &mut Self, followed, solution_context| {
                // While another solution loads nobody knows yet what there will be.
                if !followed.read(solution_context).is_loading() {
                    this.leave_missing_places(solution_context);
                }
            })
        });
        let this = context.weak_entity();
        let keys = handle_keys(context, this);
        Self {
            documents: documents.clone(),
            searches: BTreeMap::new(),
            last_operation: 0,
            last_place: BoxPlace::CurrentDocument,
            file_operations: Vec::new(),
            used_tool_window: None,
            _subscriptions: [subscription, keys].into_iter().chain(solution).collect(),
        }
    }

    /// Returns the place with which the next box begins.
    pub(crate) const fn last_place(&self) -> BoxPlace {
        self.last_place
    }

    /// Makes `place` the one with which the next box begins. After a limited selection that is the document (QUICKFIND-030).
    pub(crate) const fn keep_place(&mut self, place: BoxPlace) {
        self.last_place = if matches!(place, BoxPlace::Selection) { BoxPlace::CurrentDocument } else { place };
    }

    /// Makes every box whose place is gone look in its document (QUICKFIND-035).
    fn leave_missing_places(&self, context: &mut Context<'_, Self>) {
        for search in self.searches.values() {
            let known = search.read(context);
            if known.place().is_some_and(|place| !known.offered_places(context).contains(&place)) {
                search.update(context, |this, search_context| this.set_place(this.text.whole(), search_context));
            }
        }
    }

    /// Returns the search in `text`, if it was searched before.
    pub(crate) fn search_in(&self, text: &SearchedText) -> Option<Entity<DocumentSearch>> {
        self.searches.get(text).cloned()
    }

    /// Returns the incremental search that runs. There is never more than one.
    pub(crate) fn incremental_search(&self, app: &App) -> Option<Entity<DocumentSearch>> {
        self.searches.values().find(|search| search.read(app).incremental.is_some()).cloned()
    }

    /// Returns the state of the incremental search that runs, or null when none does or when it is in a text that whoever reads it may not use.
    fn incremental_state(&self, app: &App) -> Value {
        let documents = self.documents.read(app).documents();
        let is_closed_to_reader = |path| documents.iter().any(|entry| entry.path() == path && entry.check_access(app).is_err());
        let search = self.incremental_search(app).map(|running| running.read(app));
        let is_withheld = |text: &SearchedText| AgentPermissions::check_needs(app, &text.needs(app)).is_err();
        search
            .filter(|running| !running.text.path().is_some_and(is_closed_to_reader) && !is_withheld(&running.text))
            .and_then(|running| running.incremental_state(app))
            .unwrap_or_default()
    }

    /// Returns the active document, if one is open.
    pub(crate) fn active_document<'app>(&self, app: &'app App) -> Option<&'app DocumentEntry> {
        self.documents.read(app).active()
    }

    /// Returns the text that commands are about now: that of the tool window that the user works in, if it shows one, and otherwise that of the active document
    /// (QUICKFIND-011, QUICKFIND-036). For an agent it is always the active document.
    pub(crate) fn text_in_use(&self, app: &App) -> Option<SearchedText> {
        let in_tool_window = if is_for_an_agent(app) { None } else { ToolWindowText::in_use(app) };
        in_tool_window.map(SearchedText::ToolWindow).or_else(|| self.active_document(app).map(|entry| SearchedText::in_use_of(entry, app)))
    }

    /// Returns whether the text that commands are about can be changed.
    pub(crate) fn can_replace(&self, app: &App) -> bool {
        let document = self.text_in_use(app).and_then(|text| text.document(self.documents.read(app), app).ok());
        document.is_some_and(|entry| entry.text_snapshot(app).is_some())
    }

    /// Returns the search in the text that commands are about, if it was searched before.
    pub(crate) fn search_in_use<'app>(&self, app: &'app App) -> Option<&'app DocumentSearch> {
        self.searches.get(&self.text_in_use(app)?).map(|search| search.read(app))
    }

    /// Returns the search in the text that commands are about, which begins now if there was none.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be searched: no document is open, it shows no text, or it is closed to the agent that asks.
    pub(crate) fn search_text_in_use(this: &Entity<Self>, app: &mut App) -> Result<Entity<DocumentSearch>, String> {
        let text = this.read(app).text_in_use(app).ok_or("No document is open.")?;
        Self::search_text(this, text, app)
    }

    /// Returns the search in the active document, which begins now if there was none.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be searched, as [`Self::search_text_in_use`] does.
    pub(crate) fn search_active_document(this: &Entity<Self>, app: &mut App) -> Result<Entity<DocumentSearch>, String> {
        let text = this.read(app).active_document(app).map(|entry| SearchedText::in_use_of(entry, app)).ok_or("No document is open.")?;
        Self::search_text(this, text, app)
    }

    /// Returns the search in `text`, which begins now if there was none.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be searched by whoever asks now.
    fn search_text(this: &Entity<Self>, text: SearchedText, app: &mut App) -> Result<Entity<DocumentSearch>, String> {
        let surface = text.surface(this.read(app).documents.read(app), app)?;
        Ok(this.update(app, |quick_find, context| {
            let documents = quick_find.documents.clone();
            quick_find.search_in(&text).unwrap_or_else(|| {
                let created = context.new(|search_context| DocumentSearch::new(text.clone(), surface, &documents, search_context));
                Self::follow_number(&created, text.clone(), context);
                quick_find.searches.insert(text, created.clone());
                created
            })
        }))
    }

    /// Keeps the number in the status bar that of `search`, which is in `text`, while that is the text that the number is about.
    fn follow_number(search: &Entity<DocumentSearch>, text: SearchedText, context: &mut Context<'_, Self>) {
        let used = text.clone();
        let use_box = move |this: &mut Self, _: Entity<DocumentSearch>, _: &BoxUsed, used_context: &mut Context<'_, Self>| {
            this.used_tool_window = Some(used.clone()).filter(|searched| matches!(searched, SearchedText::ToolWindow(_)));
            this.show_number(used_context);
        };
        // Both end with the search.
        context.subscribe(search, use_box).detach();
        context
            .observe(search, move |this, _, observer_context| {
                if this.numbered_text(observer_context).as_ref() == Some(&text) {
                    this.show_number(observer_context);
                }
            })
            .detach();
    }

    /// Returns the text that the number in the status bar is about: the document in front, or the text of a tool window while its box was used last
    /// (QUICKFIND-013).
    fn numbered_text(&self, app: &App) -> Option<SearchedText> {
        self.used_tool_window.clone().or_else(|| self.active_document(app).map(|entry| SearchedText::in_use_of(entry, app)))
    }

    /// Shows the number of matches in the text that it is about in the status bar, or none when that has no open box or nothing to count. That an open box has
    /// nothing to count is as guarded as a number, because it tells that the text is no expression (DEBUGRUN-082).
    fn show_number(&self, context: &mut Context<'_, Self>) {
        let search = self.numbered_text(context).and_then(|text| self.searches.get(&text));
        let number = search.and_then(|used| {
            let numbered = used.read(context);
            let look = numbered.look(context)?;
            let shown = Some(look.number_text()).filter(|text| !text.is_empty()).map(SharedString::from);
            Some(numbered.guarded(&look.query, shown, context))
        });
        let known = number.unwrap_or_default();
        StatusMessage::set_standing_text_about(context, known.unguarded().clone(), known.needs());
    }

    /// Tells `search` whether Find in Files still does something for its box.
    pub(crate) fn tell_whether_in_files(this: &Entity<Self>, search: &Entity<DocumentSearch>, app: &mut App) {
        let text = &search.read(app).text;
        let is_in_files = this.read(app).file_operations.iter().any(|running| running.text == *text);
        search.update(app, |told, context| told.set_in_files(is_in_files, context));
    }

    /// Returns the number of the next operation.
    pub(crate) const fn next_operation(&mut self) -> u64 {
        self.last_operation = self.last_operation.saturating_add(1);
        self.last_operation
    }

    /// Returns the state of the boxes: an entry for each open document that whoever reads it may use, and one for each tool window that shows a text. When that
    /// text is withheld from the reader, the entry says only that (DEBUGRUN-082).
    fn boxes_state(&self, app: &App) -> Value {
        let documents = self.documents.read(app).documents();
        let usable = documents.into_iter().filter(|entry| entry.check_access(app).is_ok());
        let of_documents = usable.flat_map(|entry| {
            let path = entry.path().display().to_string();
            let parts: Vec<Value> = entry.text_parts(app).iter().map(|part| self.box_of_part(entry, part.name, app)).collect();
            if parts.is_empty() { vec![self.box_state(&entry.into(), ("path", &path), app)] } else { parts }
        });
        let of_tool_windows = ToolWindowText::all(app).filter_map(|(id, text)| {
            let name = text.name(app)?;
            Some(match text.check_reading(app) {
                Ok(()) => self.box_state(&SearchedText::ToolWindow(id), (id.as_str(), &name), app),
                Err(withheld) => Value::Object(Map::from_iter([(id.as_str().to_owned(), name.as_ref().into()), ("withheld".to_owned(), withheld.into())])),
            })
        });
        of_documents.chain(of_tool_windows).collect()
    }

    /// Returns the state of the box of the text called `name` that `entry` shows beside others, with its name as the side.
    fn box_of_part(&self, entry: &DocumentEntry, name: &'static str, app: &App) -> Value {
        let text = SearchedText::Part(entry.path().to_path_buf(), name);
        let mut state = self.box_state(&text, ("path", &entry.path().display().to_string()), app);
        if let Some(fields) = state.as_object_mut() {
            fields.insert("side".to_owned(), name.into());
        }
        state
    }

    /// Returns the state of the box of `text`, with the field that says which text it is. While what the box looks for is kept from whoever reads, it has
    /// besides that field only the words that say so and, unless that is kept as well, the last step, which can be one of the agent itself (DEBUGRUN-082).
    fn box_state(&self, text: &SearchedText, (kind, name): (&str, &str), app: &App) -> Value {
        // The small form of the box has a state of its own.
        let search = self.searches.get(text).map(|search| search.read(app)).filter(|search| search.incremental.is_none());
        let shown = search.and_then(|search| search.look(app));
        let needs = shown.as_ref().map_or_else(|| SharedSearch::last_query(app).needs().clone(), |look| look.query.needs().clone());
        let last_step = search.and_then(DocumentSearch::last_step).map(|step| AgentPermissions::read(app, step).map(LastStep::to_json));
        if let Err(withheld) = AgentPermissions::check_needs(app, &needs) {
            let step = last_step.and_then(Result::ok).map(|told| ("lastStep".to_owned(), told));
            return [(kind.to_owned(), name.into()), ("withheld".to_owned(), withheld.into())].into_iter().chain(step).collect();
        }
        let is_open = shown.is_some();
        let number_text = shown.as_ref().map(BoxLook::number_text).filter(|shown_number| !shown_number.is_empty());
        let closed = || BoxLook {
            query: SharedSearch::last_query(app),
            error: None,
            number: None,
            place: text.whole(),
            place_label: text.whole().label().into(),
            is_nowhere: false,
            is_searching: false,
            takes_long: false,
            direction: StepDirection::last(app),
        };
        let no_row = || ReplaceLook { is_shown: false, new_text: NewText::chosen_last(app) };
        let ReplaceLook { is_shown, new_text } = search.and_then(|open_search| open_search.replace_look(app)).unwrap_or_else(no_row);
        let tooltips = shown.as_ref().map(|look| BoxControl::tooltips_state(look, is_shown));
        let BoxLook { query, error, number, place, takes_long, .. } = shown.unwrap_or_else(closed);
        let active = self.active_document(app).map(DocumentEntry::path);
        let places: Vec<Value> = match search.filter(|_| is_open) {
            Some(open_search) => open_search.offered_places(app).into_iter().map(|offered| offered.to_json(&open_search.place_label(offered, app))).collect(),
            None => BoxPlace::offered(text, text.path().or(active), (false, false), app).into_iter().map(|offered| offered.to_json(offered.label())).collect(),
        };
        let searched_range = search.and_then(DocumentSearch::searched_range);
        let query = query.unguarded();
        let mut fields =
            Map::from_iter([(kind.to_owned(), name.into()), ("isOpen".to_owned(), is_open.into()), ("text".to_owned(), query.text.clone().into())]);
        fields.extend(SearchOption::ALL.map(|option| (option.name().to_owned(), query.is_on(option).into())));
        let rest = json!({
            "isReplaceShown": is_shown,
            "newText": new_text.text,
            "preserveCase": new_text.should_preserve_case,
            "place": place.name(),
            "places": places,
            "searchedRange": searched_range.map(|range| json!({ "start": range.start.get(), "end": range.end.get() })),
            "width": box_width(app),
            "openList": search.and_then(|open_search| open_search.open_list_name(app)),
            "expressions": search.and_then(|open_search| open_search.listed_expressions(app)).map(ExpressionTarget::state),
            "numberText": number_text,
            "matchCount": number.map(|known| known.count),
            "isCountComplete": number.is_some_and(|known| known.is_complete),
            "selectedMatch": number.and_then(|known| known.selected),
            "hasMovingLine": takes_long,
            "error": error,
            "tooltips": tooltips,
            "lastStep": last_step.map(|step| step.unwrap_or_else(|withheld| json!({ "withheld": withheld }))),
        });
        if let Value::Object(rest) = rest {
            fields.extend(rest);
        }
        Value::Object(fields)
    }
}

/// Registers Quick Find for the open `documents`: its commands, its settings and its state `quick-find.boxes` (QUICKFIND-042).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of its commands, settings or its state is already registered.
pub fn register_quick_find(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let duplicate = |name| CommandError::DuplicateId { id: CommandId::new(name) };
    register_settings(app).map_err(duplicate)?;
    let quick_find = app.new(|context| QuickFind::new(documents, context));
    register_find_commands(app, &quick_find)?;
    let searched = quick_find.clone();
    StateRegistry::register(
        app,
        INCREMENTAL_STATE,
        "The incremental search that the user runs by typing in a text: the path of the document, or null in the Output window, the text that was typed so far, whether it goes backwards and whether the text is found, which it is not while it is empty. It is null while no such search runs. While the text is kept from AI agents, it and whether it is found are null, and withheld says so and names the permission that the user can switch on.",
        Rc::new(move |reader_app| searched.read(reader_app).incremental_state(reader_app)),
    )
    .map_err(duplicate)?;
    let followed = quick_find.clone();
    FileSearches::follow(app, Rc::new(move |end, follower_app| follow_end(&followed, end, follower_app)));
    StateRegistry::register(
        app,
        BOXES_STATE,
        "The box of Quick Find of each open document, and of the Output window while that shows an output: the path of the document, or the name of the output as output, whether the box is open, its text, whether capitals and small letters differ, whether only whole words match, whether the text is a regular expression, whether the box has the row for the new text, the new text, whether that takes over the capitals of what it replaces, the place that is searched, the places to choose from, each with its name, what the box calls it and whether it is implemented, where the part of the document is that is searched, from start to end in bytes, or null when it is all of it, the width of the box, the list that is open (earlier-texts, earlier-new-texts, text-expressions, new-text-expressions, find-next or places) or null, the rows of an open list of expressions, each with its text and an explanation, or null, the number of matches in the document in words as the status bar shows it for the box that was used last, or null when there is none, that number itself, which is null while they are counted and 1000000 when there are more, whether that is all of them, which match is selected, counted from 1, whether a line moves in the box because something that was started in it takes longer, what is wrong with the text or null, the tooltip of each control that the box shows, by the name of the control, or null while the box is closed, and the last Find Next, Find Previous, Replace Next or Replace All with its operation, status (running, found or not-found), message and how many matches it replaced, or null when there was none. While the box is closed, texts and options are those that were used last. The entry of an output that is kept from AI agents has only output and withheld, which says so and names the permission that the user can switch on. The same goes for a box whose text comes from such an output, which has withheld and lastStep besides its path or output, and a last step that tells something of such an output has only withheld.",
        Rc::new(move |reader_app| quick_find.read(reader_app).boxes_state(reader_app)),
    )
    .map_err(duplicate)
}

/// Registers the page Environment > Find and Replace of the options window with the settings of Quick Find (OPTENV-006), after [`register_quick_find`] has
/// registered those.
///
/// # Errors
///
/// Returns the error of [`register_options_page`].
pub fn register_quick_find_options(app: &mut App) -> Result<(), RegistrationError> {
    let entry = OptionsEntry {
        id: "environment.find-and-replace",
        name: "Find and Replace",
        parent: Some("environment"),
        place: Some(GroupPlace::new(500)),
        search_words: &["Quick Find"],
    };
    let settings = [
        OptionsSetting::check_box(&SharedSearch::SHOW_INFORMATIONAL_MESSAGES, "Display informational messages").harmless_for_agents(),
        OptionsSetting::check_box(&SharedSearch::SHOW_WARNING_MESSAGES, "Display warning messages").harmless_for_agents(),
        OptionsSetting::check_box(&SharedSearch::FILL_FROM_EDITOR, "Automatically populate Find What with text from the editor").harmless_for_agents(),
        OptionsSetting::check_box(&LIMIT_TO_SELECTION, "Automatically limit search to selection").harmless_for_agents(),
        OptionsSetting::planned("Use editor background in the Find All References tool window"),
    ];
    let keeping = OptionsItem::Following(Rc::new(|page_app| vec![OptionsItem::Setting(keeping_results(page_app))]));
    let contents = settings.map(OptionsItem::Setting).into_iter().chain([keeping]).collect();
    register_options_page(app, OptionsPage { entry, contents })
}

/// Returns the check box for the setting of Find in Files that keeps the results of every search. Without that feature nothing would follow it.
fn keeping_results(app: &App) -> OptionsSetting {
    let label = "Keep search results by default";
    let is_there = SettingsRegistry::settings(app).iter().any(|(name, _)| *name == KEEP_RESULTS_BY_DEFAULT);
    if is_there { OptionsSetting::check_box_named(KEEP_RESULTS_BY_DEFAULT, label).harmless_for_agents() } else { OptionsSetting::planned(label) }
}
