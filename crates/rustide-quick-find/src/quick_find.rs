//! Registering Quick Find, and the [`QuickFind`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_commands::{CommandError, CommandId};
use rustide_text_search::SearchOption;
use rustide_user_interface::{
    DocumentEntry, DocumentWell, DocumentWellEvent, ExpressionTarget, FileSearches, GroupPlace, NewText, OptionsEntry, OptionsItem, OptionsPage,
    OptionsSetting, RegistrationError, SharedSearch, SolutionService, StateRegistry, register_options_page,
};
use serde_json::{Map, Value, json};

use crate::{
    box_control::BoxControl,
    box_look::{BoxLook, ReplaceLook},
    box_place::BoxPlace,
    document_search::DocumentSearch,
    file_operation::FileOperation,
    find_commands::register_find_commands,
    last_step::LastStep,
    quick_find_settings::{LIMIT_TO_SELECTION, box_width, register_settings},
    search_step::StepDirection,
    wider_search::{follow_end, stop_outdated_steps},
};

/// The state of the boxes (QUICKFIND-042).
const BOXES_STATE: &str = "quick-find.boxes";

/// Quick Find (specs/search/quick-find.md): the search in each open document that was searched.
#[derive(Debug)]
pub(crate) struct QuickFind {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The searches, by the paths of their documents. A document gets one when its box opens for the first time or something is looked for in it.
    searches: BTreeMap<PathBuf, Entity<DocumentSearch>>,
    /// The number of the last operation.
    last_operation: u64,
    /// The place that the user chose last, with which the next box begins (QUICKFIND-030).
    last_place: BoxPlace,
    /// What Find in Files does for the boxes now.
    pub(crate) file_operations: Vec<FileOperation>,
    /// Notice when a document or the solution is closed.
    _subscriptions: Vec<Subscription>,
}

impl QuickFind {
    /// Creates Quick Find for the open `documents`.
    fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscription = context.subscribe(documents, |this, _, event, well_context| match event {
            DocumentWellEvent::Closed(path) => {
                this.searches.remove(path);
                stop_outdated_steps(&well_context.entity(), well_context);
            }
            DocumentWellEvent::Activated(_) | DocumentWellEvent::ChangesDiscarded(_) => {}
        });
        let solution = SolutionService::main(context).map(|service| {
            context.observe(&service, |this: &mut Self, followed, solution_context| {
                // While another solution loads nobody knows yet what there will be.
                if !followed.read(solution_context).is_loading() {
                    this.leave_missing_places(solution_context);
                }
            })
        });
        Self {
            documents: documents.clone(),
            searches: BTreeMap::new(),
            last_operation: 0,
            last_place: BoxPlace::CurrentDocument,
            file_operations: Vec::new(),
            _subscriptions: [subscription].into_iter().chain(solution).collect(),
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
                search.update(context, |this, search_context| this.set_place(BoxPlace::CurrentDocument, search_context));
            }
        }
    }

    /// Returns the search in the document at `path`, if it was searched before.
    pub(crate) fn search_in(&self, path: &Path) -> Option<Entity<DocumentSearch>> {
        self.searches.get(path).cloned()
    }

    /// Returns the active document, if one is open.
    pub(crate) fn active_document<'app>(&self, app: &'app App) -> Option<&'app DocumentEntry> {
        self.documents.read(app).active()
    }

    /// Returns the search in the active document, if it was searched before.
    pub(crate) fn active_search<'app>(&self, app: &'app App) -> Option<&'app DocumentSearch> {
        self.searches.get(self.active_document(app)?.path()).map(|search| search.read(app))
    }

    /// Returns the active document and the search in it, which begins now if there was none.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be searched: none is open, it shows no text, or it is closed to the agent that asks.
    pub(crate) fn search_active_document(this: &Entity<Self>, app: &mut App) -> Result<(DocumentEntry, Entity<DocumentSearch>), String> {
        let entry = this.read(app).active_document(app).cloned().ok_or("No document is open.")?;
        let surface = entry.text_surface(app)?.ok_or("This document shows no text that can be searched.")?;
        let search = this.update(app, |quick_find, context| {
            let documents = quick_find.documents.clone();
            let found = quick_find.searches.get(entry.path()).cloned();
            found.unwrap_or_else(|| {
                let created = context.new(|search_context| DocumentSearch::new(&entry, surface, &documents, search_context));
                quick_find.searches.insert(entry.path().to_path_buf(), created.clone());
                created
            })
        });
        Ok((entry, search))
    }

    /// Returns the number of the next operation.
    pub(crate) const fn next_operation(&mut self) -> u64 {
        self.last_operation = self.last_operation.saturating_add(1);
        self.last_operation
    }

    /// Returns the state of the boxes: an entry for each open document that whoever reads it may use.
    fn boxes_state(&self, app: &App) -> Value {
        let documents = self.documents.read(app).documents();
        documents.into_iter().filter(|entry| entry.check_access(app).is_ok()).map(|entry| self.box_state(entry, app)).collect()
    }

    /// Returns the state of the box of the document of `entry`.
    fn box_state(&self, entry: &DocumentEntry, app: &App) -> Value {
        let search = self.searches.get(entry.path()).map(|search| search.read(app));
        let shown = search.and_then(|search| search.look(app));
        let is_open = shown.is_some();
        let number_text = shown.as_ref().map(BoxLook::number_text).filter(|text| !text.is_empty());
        let closed = || BoxLook {
            query: SharedSearch::last_query(app),
            error: None,
            number: None,
            place: BoxPlace::CurrentDocument,
            place_label: BoxPlace::CurrentDocument.label().into(),
            is_nowhere: false,
            is_searching: false,
            direction: StepDirection::last(app),
        };
        let no_row = || ReplaceLook { is_shown: false, new_text: NewText::chosen_last(app) };
        let ReplaceLook { is_shown, new_text } = search.and_then(|open_search| open_search.replace_look(app)).unwrap_or_else(no_row);
        let tooltips = shown.as_ref().map(|look| BoxControl::tooltips_state(look, is_shown));
        let BoxLook { query, error, number, place, .. } = shown.unwrap_or_else(closed);
        let places: Vec<Value> = match search.filter(|_| is_open) {
            Some(open_search) => open_search.offered_places(app).into_iter().map(|offered| offered.to_json(&open_search.place_label(offered, app))).collect(),
            None => BoxPlace::offered(entry.path(), (false, false), app).into_iter().map(|offered| offered.to_json(offered.label())).collect(),
        };
        let searched_range = search.and_then(DocumentSearch::searched_range);
        let mut fields = Map::from_iter([
            ("path".to_owned(), entry.path().display().to_string().into()),
            ("isOpen".to_owned(), is_open.into()),
            ("text".to_owned(), query.text.clone().into()),
        ]);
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
            "error": error,
            "tooltips": tooltips,
            "lastStep": search.and_then(DocumentSearch::last_step).map(LastStep::to_json),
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
    let followed = quick_find.clone();
    FileSearches::follow(app, Rc::new(move |end, follower_app| follow_end(&followed, end, follower_app)));
    StateRegistry::register(
        app,
        BOXES_STATE,
        "The box of Quick Find of each open document: its path, whether the box is open, its text, whether capitals and small letters differ, whether only whole words match, whether the text is a regular expression, whether the box has the row for the new text, the new text, whether that takes over the capitals of what it replaces, the place that is searched, the places to choose from, each with its name, what the box calls it and whether it is implemented, where the part of the document is that is searched, from start to end in bytes, or null when it is all of it, the width of the box, the list that is open (earlier-texts, earlier-new-texts, text-expressions, new-text-expressions, find-next or places) or null, the rows of an open list of expressions, each with its text and an explanation, or null, the number of matches in the document in words as the box shows it, or null when it shows none, that number itself, which is null while they are counted and 1000000 when there are more, whether that is all of them, which match is selected, counted from 1, what is wrong with the text or null, the tooltip of each control that the box shows, by the name of the control, or null while the box is closed, and the last Find Next, Find Previous, Replace Next or Replace All with its operation, status (running, found or not-found), message and how many matches it replaced, or null when there was none. While the box is closed, texts and options are those that were used last.",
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
    let contents = [
        OptionsSetting::check_box(&SharedSearch::SHOW_INFORMATIONAL_MESSAGES, "Display informational messages").harmless_for_agents(),
        OptionsSetting::check_box(&SharedSearch::SHOW_WARNING_MESSAGES, "Display warning messages").harmless_for_agents(),
        OptionsSetting::check_box(&SharedSearch::FILL_FROM_EDITOR, "Automatically populate Find What with text from the editor").harmless_for_agents(),
        OptionsSetting::check_box(&LIMIT_TO_SELECTION, "Automatically limit search to selection").harmless_for_agents(),
        OptionsSetting::planned("Use editor background in the Find All References tool window"),
        OptionsSetting::planned("Keep search results by default"),
    ];
    register_options_page(app, OptionsPage { entry, contents: contents.map(OptionsItem::Setting).to_vec() })
}
