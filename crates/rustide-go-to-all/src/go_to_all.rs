//! The [`GoToAll`] type.

use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_commands::{CommandError, CommandId, CommandOrigin, Guarded};
use rustide_editor::text_at_hand;
use rustide_editor_view::EditorView;
use rustide_host_protocol::{ListDeclarationsOutcome, ListDeclarationsRequest, MessageFromHost, MessageToHost};
use rustide_platform::{PathDestination, PathMap};
use rustide_text::TextVersion;
use rustide_text_search::{MAXIMUM_TEXT_LENGTH, SearchOption, TextPattern};
use rustide_user_interface::{
    CommandDispatcher, DocumentFocus, DocumentWell, FileAccess, LanguageHost, LanguageKnowledge, RegistrationError, SettingsRegistry, SharedSearch,
    SolutionService, StatusMessage, SystemEncoding, agent_refusal, drop_in_background, go_to_name, go_to_place,
};
use rustide_workspace::{LanguageHostClient, SolutionTree, SourcePosition};

use crate::{
    box_choices::BoxChoices,
    box_place::BoxPlace,
    box_session::{BoxOwner, BoxSession, ShownPreview},
    declaration_index::DeclarationIndex,
    found_row::{FoundRow, RowIdentity, RowKind},
    go_to_commands::register_commands,
    go_to_state::register_state,
    go_to_window::GoToWindow,
    line_search::{LineSources, search_lines},
    name_search::{FoundRows, NameSources, matching_files, recent_or_file_row, search_names},
    recent_files::RecentFiles,
    search_filter::SearchFilter,
    search_place::{SearchPlace, SearchReach},
    search_scope::SearchScope,
    solution_files::SolutionFiles,
    typed_query::TypedQuery,
};

/// How many batches of declarations come in before the names are looked for again.
const BATCHES_PER_SEARCH: usize = 10;

/// How long the selection rests before the preview follows, so that going through the rows opens no file of those that are passed.
const PREVIEW_DELAY: Duration = Duration::from_millis(80);

/// How long the text of the active document rests before its declarations are asked for again.
const LISTING_DELAY: Duration = Duration::from_millis(500);

/// What a command says that needs the box.
const NOT_OPEN: &str = "Go To All is not open.";

/// What an agent is told while a person has the box open (GOTOALL-020).
const IN_USE: &str = "A person has Go To All open. Its state can be read, and it can be used again once they have closed it.";

/// What was searched last, and the row that was chosen (GOTOALL-004).
#[derive(Debug, Clone)]
struct LastSearch {
    /// The filter.
    filter: Option<SearchFilter>,
    /// The text behind its prefix.
    text: Guarded<String>,
    /// The row that was selected.
    chosen: Option<RowIdentity>,
}

/// Go To All: the box, the searches behind it, and what they look in.
#[derive(Debug)]
pub struct GoToAll {
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The box, while it is open.
    pub(crate) session: Option<BoxSession>,
    /// The files of the solution, as far as they were collected.
    pub(crate) files: Arc<SolutionFiles>,
    /// The tree that they are from.
    tree: Option<Arc<SolutionTree>>,
    /// Collects them again.
    files_task: Option<Task<()>>,
    /// What they declare, as far as the language host has told it.
    declarations: Arc<DeclarationIndex>,
    /// Whether that is all.
    knows_declarations: bool,
    /// Takes the list from the language host.
    listing: Option<Task<()>>,
    /// Waits until the text of the active document rests.
    listing_delay: Option<Task<()>>,
    /// How much the language services knew when the last list was asked for, and whether they lacked the solution.
    listed_at: Option<(u64, bool)>,
    /// The active document and its text when the last list was asked for.
    listed_text: Option<(PathBuf, TextVersion)>,
    /// The files that were open last.
    recent: RecentFiles,
    /// What was searched last.
    last: Option<LastSearch>,
    /// Where the files of the rows were found to lead, for the agents.
    pub(crate) destinations: PathMap<PathDestination>,
    /// The solution that all this is about.
    solution_path: Option<PathBuf>,
    /// Follow the solution, the documents, the language services and the settings.
    _subscriptions: [Subscription; 4],
}

impl GoToAll {
    /// Creates Go To All over the open `solution` and the open `documents`, and registers its commands, its state and its settings.
    ///
    /// # Errors
    ///
    /// Returns which of them is registered already.
    pub fn create(app: &mut App, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) -> Result<Entity<Self>, RegistrationError> {
        let duplicate = |id: &'static str| CommandError::DuplicateId { id: CommandId::new(id) };
        BoxChoices::register_settings(app).map_err(duplicate)?;
        BoxPlace::register_setting(app).map_err(duplicate)?;
        let feature = app.new(|context| {
            let subscriptions = [
                context.observe(solution, |this: &mut Self, _, observer_context| this.follow_solution(observer_context)),
                context.observe(documents, |this, _, observer_context| this.follow_documents(observer_context)),
                context.observe_global::<LanguageKnowledge>(Self::follow_knowledge),
                context.observe_global::<SettingsRegistry>(Self::follow_settings),
            ];
            Self {
                solution: solution.clone(),
                documents: documents.clone(),
                session: None,
                files: Arc::default(),
                tree: None,
                files_task: None,
                declarations: Arc::default(),
                knows_declarations: false,
                listing: None,
                listing_delay: None,
                listed_at: None,
                listed_text: None,
                recent: RecentFiles::default(),
                last: None,
                destinations: PathMap::default(),
                solution_path: None,
                _subscriptions: subscriptions,
            }
        });
        register_commands(app, &feature)?;
        register_state(app, &feature)?;
        Ok(feature)
    }

    /// Returns whether a solution is open to search in.
    pub(crate) fn has_solution(&self, app: &App) -> bool {
        self.solution.read(app).session().is_some()
    }

    /// Returns whether more may be found once the solution, its files or what they declare is known (GOTOALL-012).
    pub(crate) fn is_incomplete(&self, app: &App) -> bool {
        self.solution.read(app).is_loading() || self.files_task.is_some() || !self.knows_declarations || LanguageKnowledge::lacks_solution(app)
    }

    /// Opens the box with `filter` on (GOTOALL-001). The text is `text`, or else the word at the caret, or else what was searched last (GOTOALL-004). For an
    /// agent nothing is drawn (GOTOALL-020).
    ///
    /// # Errors
    ///
    /// Returns why it stays closed: no solution is open, a person has it open when an agent asks, or no dialog can be opened now.
    pub(crate) fn open(this: &Entity<Self>, filter: Option<SearchFilter>, text: Option<&Guarded<String>>, app: &mut App) -> Result<(), String> {
        let owner = owner_now(app);
        // First, because another solution closes the box and forgets what was searched.
        this.update(app, Self::follow_solution);
        let feature = this.read(app);
        if !feature.has_solution(app) {
            return Err("There is no open solution to search in.".to_owned());
        }
        feature.check_owner(owner)?;
        if owner == BoxOwner::Person && feature.session.as_ref().is_some_and(|session| session.dialog.is_some()) {
            // It is open already, and changes only what the command stands for.
            return this.update(app, |shown, context| match text {
                Some(text) => shown.set_text(text.with_value(TypedQuery::typed(filter, text.unguarded())), true, context),
                None => shown.set_filter(filter, context),
            });
        }
        let (words, chosen) = feature.first_text(filter, text, app);
        let typed = words.with_value(TypedQuery::typed(filter, words.unguarded()));
        let mut session = BoxSession::new((owner, FileAccess::now(app)), typed, BoxChoices::chosen_last(app));
        session.chosen = chosen;
        if owner == BoxOwner::Person {
            let (place, smallest) = (BoxPlace::to_open_at(app), GoToWindow::smallest_size(app));
            session.dialog = GoToWindow::open(this, place, smallest, app).map_err(|error| error.to_string())?;
        }
        this.update(app, |shown, context| {
            let before = shown.session.replace(session);
            drop_in_background(before.map(|earlier| earlier.rows), context);
            shown.follow_solution(context);
            shown.list_declarations(context);
            shown.search(context);
        });
        Ok(())
    }

    /// Returns what stands in the field at first, behind the prefix, and the row that is selected again when that was searched last.
    fn first_text(&self, filter: Option<SearchFilter>, text: Option<&Guarded<String>>, app: &App) -> (Guarded<String>, Option<RowIdentity>) {
        if filter == Some(SearchFilter::RecentFiles) {
            // The list is what the user wants to see, and not what of it fits the word at the caret (GOTOALL-024).
            return (text.cloned().unwrap_or_else(|| "".into()), None);
        }
        let words = text.cloned().or_else(|| self.word_at_caret(app)).or_else(|| self.last.as_ref().map(|last| last.text.clone())).unwrap_or_else(|| "".into());
        let same = self.last.as_ref().filter(|last| last.filter == filter && last.text.unguarded() == words.unguarded());
        (words, same.and_then(|last| last.chosen.clone()))
    }

    /// Returns the word at the caret of the active document, also when the caret is directly behind it. An agent has none, because it says what it looks for.
    fn word_at_caret(&self, app: &App) -> Option<Guarded<String>> {
        if owner_now(app) == BoxOwner::Agent {
            return None;
        }
        let entry = self.documents.read(app).active()?;
        let (snapshot, caret) = (entry.text_snapshot(app)?, entry.caret_position(app)?);
        let word = text_at_hand(&snapshot, (caret, caret), MAXIMUM_TEXT_LENGTH)?;
        Some(Guarded::new(word, entry.reading_needs(app)))
    }

    /// Checks that `owner` may change the box: an agent may not while a person has it open.
    fn check_owner(&self, owner: BoxOwner) -> Result<(), String> {
        let is_a_persons = self.session.as_ref().is_some_and(|session| session.owner == BoxOwner::Person);
        if owner == BoxOwner::Agent && is_a_persons { Err(agent_refusal(IN_USE)) } else { Ok(()) }
    }

    /// Returns the open box for a command that changes it.
    ///
    /// # Errors
    ///
    /// Returns that it is not open, or that a person has it open when an agent asks.
    fn session_to_change(&mut self, app: &App) -> Result<&mut BoxSession, String> {
        self.check_owner(owner_now(app))?;
        let session = self.session.as_mut().ok_or_else(|| NOT_OPEN.to_owned())?;
        session.access = FileAccess::now(app);
        Ok(session)
    }

    /// Makes `typed` the whole text of the field and searches for it. `is_set` says that it was not typed there, so that the field takes it over.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn set_text(&mut self, typed: Guarded<String>, is_set: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let before = self.session_to_change(context)?.typed.clone();
        // What a person makes of a word that is kept from agents is kept from them too.
        let changed = if typed.needs().is_empty() { SharedSearch::with_typed_text(context, &before, typed.unguarded().clone()) } else { typed };
        let session = self.session_to_change(context)?;
        session.typed = changed;
        session.set_count = session.set_count.saturating_add(u64::from(is_set));
        session.chosen = None;
        self.search(context);
        Ok(())
    }

    /// Turns `filter` on in place of another one, or all off, and keeps the text (GOTOALL-006).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn set_filter(&mut self, filter: Option<SearchFilter>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session_to_change(context)?;
        let typed = session.typed.with_value(TypedQuery::typed(filter, &session.query().text));
        self.set_text(typed, true, context)
    }

    /// Lets the filter that is on look in `scope` (GOTOALL-007).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn set_scope(&mut self, scope: SearchScope, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_choices(context, |choices, filter| choices.set_scope(filter, scope))?;
        self.search(context);
        Ok(())
    }

    /// Turns `option` on or off (GOTOALL-008).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns, or that the options belong to the filter for text.
    pub(crate) fn toggle_option(&mut self, option: SearchOption, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.session_to_change(context)?.query().filter != Some(SearchFilter::Text) {
            return Err("The options for text need the filter text.".to_owned());
        }
        self.change_choices(context, |choices, _| choices.toggle(option))?;
        self.search(context);
        Ok(())
    }

    /// Shows or hides the preview (GOTOALL-013).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn toggle_preview(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change_choices(context, |choices, _| choices.shows_preview = !choices.shows_preview)?;
        self.follow_selection(context);
        Ok(())
    }

    /// Lets `change` change what the box is set to, and keeps it when a person did it.
    fn change_choices(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut BoxChoices, Option<SearchFilter>)) -> Result<(), String> {
        let session = self.session_to_change(context)?;
        let filter = session.query().filter;
        change(&mut session.choices, filter);
        let (choices, owner) = (session.choices.clone(), session.owner);
        if owner == BoxOwner::Person {
            choices.keep(context);
        }
        Ok(())
    }

    /// Returns the places of the rows that whoever asks may know of, in their order (GOTOALL-021).
    pub(crate) fn told_rows(&self, app: &App) -> Vec<usize> {
        let access = FileAccess::now(app);
        let rows = self.session.as_ref().map_or(&[][..], |session| &session.rows);
        let is_told = |row: &FoundRow| access.is_unrestricted() || row.is_for(&access, self.destinations.get(&row.path));
        rows.iter().enumerate().filter(|(_, row)| is_told(row)).map(|(position, _)| position).collect()
    }

    /// Selects the row with this number, counted from 0 among those that whoever asks may know of (GOTOALL-015).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns, or that there is no such row.
    pub(crate) fn select_row(&mut self, number: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let position = self.told_rows(context).get(number).copied();
        let session = self.session_to_change(context)?;
        session.choose(position.ok_or_else(|| format!("There is no row {number}."))?);
        self.follow_selection(context);
        Ok(())
    }

    /// Moves the selection by `count` rows, up to the first or the last one (GOTOALL-014).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn move_selection(&mut self, count: isize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let told = self.told_rows(context);
        let session = self.session_to_change(context)?;
        let current = told.partition_point(|position| *position < session.selected);
        let wanted = current.saturating_add_signed(count).min(told.len().saturating_sub(1));
        if let Some(position) = told.get(wanted) {
            session.choose(*position);
        }
        self.follow_selection(context);
        Ok(())
    }

    /// Closes the box and remembers what was searched (GOTOALL-017).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns.
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.session_to_change(context)?;
        self.end(context);
        Ok(())
    }

    /// Closes the box, whoever has it open.
    fn end(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.take() else { return };
        let query = session.query();
        if !query.text.is_empty() {
            let chosen = session.selected_row().map(|row| row.identity());
            self.last = Some(LastSearch { filter: query.filter, text: session.typed.with_value(query.text), chosen });
        }
        if let Some(dialog) = session.dialog {
            dialog.close(context);
        }
        drop_in_background((session.rows, session.names.found, session.lines.found), context);
        self.destinations = PathMap::default();
        self.listing = None;
        self.listed_at = None;
        context.notify();
    }

    /// Goes to the selected row and closes the box (GOTOALL-016). The disk is asked first, in the background, whether the file is still there; when it is not,
    /// the box stays and says so.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::session_to_change`] returns, or that no row is selected.
    pub(crate) fn go(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let session = self.session_to_change(context)?;
        // An agent acts only on rows that its own search has found, and where they lead is looked at below.
        let access = session.access.clone();
        let row = session.selected_row().cloned().ok_or_else(|| "No result is selected.".to_owned())?;
        let is_open = self.documents.read(context).find(&row.path).is_some();
        let (path, origin) = (row.path.clone(), CommandDispatcher::origin(context));
        let looking = context.background_spawn(async move {
            access.follow(&path)?;
            if is_open || path.is_file() { Ok(()) } else { Err(format!("{} is not there any more.", path.display())) }
        });
        let going = context.spawn(async move |this, task_context| {
            let found = looking.await;
            task_context.update(|app| {
                if let Some(feature) = this.upgrade() {
                    Self::finish_going(&feature, &row, (found, origin), app);
                }
            });
        });
        if let Some(open) = self.session.as_mut() {
            open.message = None;
            open.going = Some(going);
        }
        Ok(())
    }

    /// Goes to `row` when its file was `found`, for whoever `origin` says asked for it.
    fn finish_going(this: &Entity<Self>, row: &FoundRow, (found, origin): (Result<(), String>, CommandOrigin), app: &mut App) {
        let documents = this.read(app).documents.clone();
        let gone = found.and_then(|()| {
            let is_box_open = this.update(app, |feature, context| {
                let is_open = feature.session.is_some();
                feature.end(context);
                is_open
            });
            if !is_box_open {
                return Ok(());
            }
            CommandDispatcher::run_for(app, origin, |going_app| match row.position {
                Some(position) => go_to_name(&documents, &row.path, position, DocumentFocus::Moves, going_app),
                None => go_to_place(&documents, &row.path, None, DocumentFocus::Moves, going_app),
            })
        });
        if let Err(reason) = gone {
            let message = Guarded::new(reason, FileAccess::needs_of(app, &row.path, None));
            StatusMessage::set_guarded(app, message.clone());
            this.update(app, |feature, context| {
                if let Some(session) = feature.session.as_mut() {
                    session.message = Some(message);
                    session.going = None;
                }
                context.notify();
            });
        }
    }

    /// Looks again for what the text asks for, in place of what is being looked for (GOTOALL-012).
    fn search(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut() else { return };
        session.message = None;
        let query = session.query();
        let wants_recent_files = query.filter == Some(SearchFilter::RecentFiles);
        if query.is_empty() || wants_recent_files {
            let rows = if wants_recent_files || query.filter.is_none() { self.recent_rows(&query, context) } else { Vec::new() };
            let Some(emptied) = self.session.as_mut() else { return };
            emptied.names.begin(None);
            emptied.lines.begin(None);
            emptied.names.found = FoundRows { rows, has_more: false };
        } else {
            self.search_names(context);
            self.search_lines(&query, context);
        }
        self.show_rows(context);
    }

    /// Looks again for names only, because more of them are known.
    fn search_names(&mut self, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_ref() else { return };
        let query = session.query();
        let wants_names = !query.is_empty() && query.filter != Some(SearchFilter::Text);
        let task = wants_names.then(|| {
            let reach = SearchReach { place: self.search_place(session, context), access: session.access.clone() };
            let sources = NameSources {
                files: self.files_in(&reach.place),
                declarations: Arc::clone(&self.declarations),
                active_document: self.active_document(context),
                reach,
            };
            let executor = context.background_executor().clone();
            let found = context.background_spawn(search_names(query, sources, executor));
            context.spawn(async move |this, task_context| {
                let rows = found.await;
                let taken = this.update(task_context, |feature, update_context| feature.take_names(rows, update_context));
                if taken.is_err() {
                    tracing::debug!("Go To All is gone");
                }
            })
        });
        if let Some(searched) = self.session.as_mut() {
            searched.names.begin(task);
        }
    }

    /// Takes the names that were `found`.
    fn take_names(&mut self, found: FoundRows, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut() else { return };
        session.names.add(found);
        session.names.finish();
        if session.lines.is_from_before {
            // Lines with another text make no sense below the new names.
            session.lines.found = FoundRows::default();
        }
        self.show_rows(context);
    }

    /// Looks for the lines that `query` asks for.
    fn search_lines(&mut self, query: &TypedQuery, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut() else { return };
        if !query.wants(SearchFilter::Text) {
            session.lines.begin(None);
            return;
        }
        // Without the filter, white space around a name does not count (GOTOALL-009).
        let text = if query.filter.is_some() { query.text.clone() } else { query.text.trim().to_owned() };
        let pattern = match TextPattern::new(&session.choices.text_query(query.filter, text)) {
            Ok(pattern) => pattern,
            Err(reason) => {
                session.message = Some(session.typed.with_value(reason));
                session.lines.begin(None);
                return;
            }
        };
        let Some(searched) = self.session.as_ref() else { return };
        let reach = SearchReach { place: self.search_place(searched, context), access: searched.access.clone() };
        let sources = LineSources {
            files: self.files_in(&reach.place),
            documents: Arc::new(self.open_texts(&reach, context)),
            reach,
            detection: SystemEncoding::detection(context),
        };
        let (news, told) = async_channel::unbounded();
        let executor = context.background_executor().clone();
        let searching = context.background_spawn(async move { search_lines(pattern, sources, &news, executor).await });
        let task = context.spawn(async move |this, task_context| {
            while let Ok(mut found) = told.recv().await {
                // What has come in meanwhile is shown at once.
                while let Ok(more) = told.try_recv() {
                    found.rows.extend(more.rows);
                    found.has_more |= more.has_more;
                }
                if this.update(task_context, |feature, update_context| feature.take_lines(found, update_context)).is_err() {
                    return;
                }
            }
            let ended = searching.await;
            if this.update(task_context, |feature, update_context| feature.finish_lines(ended.err(), update_context)).is_err() {
                tracing::debug!("Go To All is gone");
            }
        });
        if let Some(begun) = self.session.as_mut() {
            begun.lines.begin(Some(task));
        }
    }

    /// Takes lines that were `found`.
    fn take_lines(&mut self, found: FoundRows, context: &mut Context<'_, Self>) {
        if let Some(session) = self.session.as_mut() {
            session.lines.add(found);
            self.show_rows(context);
        }
    }

    /// Takes that all lines were found, or that there was a `failure`.
    fn finish_lines(&mut self, failure: Option<String>, context: &mut Context<'_, Self>) {
        if let Some(session) = self.session.as_mut() {
            session.lines.finish();
            if let Some(reason) = failure {
                session.message = Some(session.typed.with_value(reason));
            }
            self.show_rows(context);
        }
    }

    /// Shows the rows that are there now.
    fn show_rows(&mut self, context: &mut Context<'_, Self>) {
        if let Some(session) = self.session.as_mut() {
            session.join_rows();
        }
        self.follow_selection(context);
    }

    /// Returns the rows for the files that were open last and that `query` asks for (GOTOALL-005, GOTOALL-024). Those that are none of the solution's are left
    /// out once its files are known.
    fn recent_rows(&self, query: &TypedQuery, app: &App) -> Vec<Arc<FoundRow>> {
        let Some(session) = self.session.as_ref() else { return Vec::new() };
        let active = self.active_document(app);
        let reach = query.filter.map(|_| SearchReach { place: self.search_place(session, app), access: session.access.clone() });
        let is_shown = |path: &&Path| {
            (self.files.files.is_empty() || self.files.get(path).is_some())
                && session.access.check(path, None).is_ok()
                && reach.as_ref().is_none_or(|limit| limit.holds(path, &self.files))
        };
        let rows = self.recent.without(active.as_deref()).filter(is_shown).map(|path| recent_or_file_row(path, RowKind::RecentFile, &self.files));
        if query.is_empty() { rows.map(Arc::new).collect() } else { matching_files(rows, &query.text) }
    }

    /// Returns the file of the active document.
    fn active_document(&self, app: &App) -> Option<PathBuf> {
        self.documents.read(app).active().filter(|entry| entry.is_file_document()).map(|entry| entry.path().to_path_buf())
    }

    /// Returns where `session` looks: the scope of its filter, seen from the active document.
    fn search_place(&self, session: &BoxSession, app: &App) -> SearchPlace {
        let active = self.active_document(app);
        match session.choices.scope(session.query().filter) {
            SearchScope::EntireSolution => SearchPlace::Solution,
            SearchScope::CurrentDocument => active.map_or(SearchPlace::Nothing, SearchPlace::Document),
            SearchScope::CurrentProject => {
                let project = active.and_then(|path| self.files.get(&path)?.project.clone());
                project.map_or(SearchPlace::Nothing, |named| SearchPlace::Project(named.path.clone()))
            }
        }
    }

    /// Returns the files to look at for `place`. The active document is looked at also when it is none of the solution's files.
    fn files_in(&self, place: &SearchPlace) -> Arc<SolutionFiles> {
        match place {
            SearchPlace::Document(path) => Arc::new(self.files.only(path)),
            SearchPlace::Solution | SearchPlace::Project(_) | SearchPlace::Nothing => Arc::clone(&self.files),
        }
    }

    /// Returns the texts of the open documents that somebody with `reach` may read.
    fn open_texts(&self, reach: &SearchReach, app: &App) -> PathMap<rustide_text::TextSnapshot> {
        let mut texts = PathMap::default();
        for entry in self.documents.read(app).documents() {
            let is_allowed = reach.access.is_unrestricted() || reach.access.check_told_file(entry.path(), entry.destination(app).as_ref()).is_ok();
            if let Some(snapshot) = entry.text_snapshot(app).filter(|_| is_allowed && entry.is_file_document()) {
                texts.insert(entry.path(), snapshot);
            }
        }
        texts
    }

    /// Follows the solution: forgets everything when it is another one, and collects its files again when its tree has changed.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let solution = self.solution.read(context);
        let (path, tree) = (solution.session().map(|session| session.solution().path().to_path_buf()), solution.tree());
        if path != self.solution_path {
            self.end(context);
            self.solution_path = path;
            self.recent.clear();
            self.last = None;
            self.knows_declarations = false;
            drop_in_background((mem::take(&mut self.files), mem::take(&mut self.declarations), self.tree.take()), context);
            self.files_task = None;
            self.follow_documents(context);
        }
        let is_known = match (&self.tree, &tree) {
            (Some(known), Some(current)) => Arc::ptr_eq(known, current),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if is_known || self.session.is_none() {
            context.notify();
            return;
        }
        self.tree.clone_from(&tree);
        let Some(tree) = tree else { return };
        let collecting = context.background_spawn(async move { SolutionFiles::of(&tree) });
        self.files_task = Some(context.spawn(async move |this, task_context| {
            let files = collecting.await;
            let taken = this.update(task_context, |feature, update_context| {
                feature.files_task = None;
                let before = mem::replace(&mut feature.files, Arc::new(files));
                drop_in_background(before, update_context);
                feature.search(update_context);
            });
            if taken.is_err() {
                tracing::debug!("Go To All is gone");
            }
        }));
        context.notify();
    }

    /// Follows the open documents: notes the active one, and asks for the declarations again once its text has changed and rests (GOTOALL-022).
    fn follow_documents(&mut self, context: &mut Context<'_, Self>) {
        if self.solution_path.is_some()
            && let Some(path) = self.active_document(context)
        {
            self.recent.note(&path);
        }
        if self.session.is_none() || self.listed_text == self.active_text(context) {
            return;
        }
        self.listing_delay = Some(context.spawn(async move |this, task_context| {
            task_context.background_executor().timer(LISTING_DELAY).await;
            if this.update(task_context, Self::list_declarations).is_err() {
                tracing::debug!("Go To All is gone");
            }
        }));
    }

    /// Returns which text the active document has.
    fn active_text(&self, app: &App) -> Option<(PathBuf, TextVersion)> {
        let entry = self.documents.read(app).active()?;
        Some((entry.path().to_path_buf(), entry.text_snapshot(app)?.version()))
    }

    /// Follows the language services: asks them again when they know something else.
    fn follow_knowledge(&mut self, context: &mut Context<'_, Self>) {
        let now = Some((LanguageKnowledge::change_count(context), LanguageKnowledge::lacks_solution(context)));
        if self.session.is_some() && self.listed_at != now {
            self.list_declarations(context);
        }
        context.notify();
    }

    /// Follows the settings with a person's box.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let choices = BoxChoices::chosen_last(context);
        let Some(session) = self.session.as_mut().filter(|session| session.owner == BoxOwner::Person && session.choices != choices) else { return };
        session.choices = choices;
        self.search(context);
    }

    /// Asks the language host for the declarations that changed since the last list, and takes them in the background (GOTOALL-022).
    fn list_declarations(&mut self, context: &mut Context<'_, Self>) {
        self.listing_delay = None;
        self.listed_at = Some((LanguageKnowledge::change_count(context), LanguageKnowledge::lacks_solution(context)));
        self.listed_text = self.active_text(context);
        let Some(client) = LanguageHost::client(context).filter(|_| self.session.is_some()) else { return };
        let (news, told) = async_channel::unbounded();
        let index = Arc::clone(&self.declarations);
        let taking = context.background_spawn(async move { take_declarations(&client, &index, &news).await });
        self.listing = Some(context.spawn(async move |this, task_context| {
            while told.recv().await.is_ok() {
                if this.update(task_context, Self::search_names_again).is_err() {
                    return;
                }
            }
            let is_complete = taking.await;
            let taken = this.update(task_context, |feature, update_context| {
                feature.knows_declarations |= is_complete;
                feature.listing = None;
                feature.search_names_again(update_context);
                update_context.notify();
            });
            if taken.is_err() {
                tracing::debug!("Go To All is gone");
            }
        }));
    }

    /// Looks for the names again unless there is no text, or the search for them has yet to end.
    fn search_names_again(&mut self, context: &mut Context<'_, Self>) {
        let looks_for_names = |query: &TypedQuery| !query.is_empty() && query.filter != Some(SearchFilter::RecentFiles);
        if self.session.as_ref().is_some_and(|session| session.names.task.is_none() && looks_for_names(&session.query())) {
            self.search_names(context);
        }
    }

    /// Lets the preview follow the selection, once that rests (GOTOALL-013).
    fn follow_selection(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(session) = self.session.as_mut() else { return };
        let row = session.selected_row().filter(|_| session.choices.shows_preview).cloned();
        let shown = session.preview.as_ref().map(|preview| &preview.row);
        if shown == row.as_ref() {
            session.preview_task = None;
            return;
        }
        let Some(row) = row else {
            session.preview = None;
            session.preview_task = None;
            return;
        };
        let access = session.access.clone();
        session.preview_task = Some(context.spawn(async move |this, task_context| {
            task_context.background_executor().timer(PREVIEW_DELAY).await;
            if this.update(task_context, |feature, update_context| feature.show_preview(row, access, update_context)).is_err() {
                tracing::debug!("Go To All is gone");
            }
        }));
    }

    /// Shows `row` in the preview, whose file is read with `access`. An editor that has the file already goes on with it.
    fn show_preview(&mut self, row: Arc<FoundRow>, access: FileAccess, context: &mut Context<'_, Self>) {
        let Some(session) = self.session.as_mut() else { return };
        let (place, length) = (row.position.unwrap_or(SourcePosition { line: 1, column: None }), row.length);
        let known = session.preview.take().filter(|preview| preview.row.path == row.path).map(|preview| preview.editor);
        let editor = if let Some(editor) = known {
            editor.update(context, |view, view_context| view.show_in_open_preview(place, length, view_context));
            editor
        } else {
            EditorView::open_preview(row.path.clone(), place, length, access, context)
        };
        session.preview = Some(ShownPreview { row, editor });
        session.preview_task = None;
        context.notify();
    }

    /// Looks where the files of the rows lead, before an agent reads them (GOTOALL-021).
    pub(crate) fn look_for_reading(&mut self, context: &mut Context<'_, Self>) -> Task<()> {
        let access = FileAccess::now(context);
        let paths = self.session.as_ref().map_or_default(BoxSession::paths);
        if access.is_unrestricted() || paths.is_empty() {
            return Task::ready(());
        }
        let looking = context.background_spawn(async move {
            let mut destinations = PathMap::default();
            // A name that is closed to the agent is not even looked for, since it can lead to another computer.
            for path in paths.into_iter().filter(|path| access.check(path, None).is_ok()) {
                destinations.insert(&path, PathDestination::of(&path));
            }
            destinations
        });
        context.spawn(async move |this, task_context| {
            let destinations = looking.await;
            if this.update(task_context, |feature, _| feature.destinations = destinations).is_err() {
                tracing::debug!("Go To All is gone");
            }
        })
    }
}

/// Returns whose box a command that runs now opens or changes. What Rustide itself does, it does for the person.
fn owner_now(app: &App) -> BoxOwner {
    match CommandDispatcher::origin(app) {
        CommandOrigin::Agent(_) => BoxOwner::Agent,
        CommandOrigin::User | CommandOrigin::Rustide => BoxOwner::Person,
    }
}

/// Takes the declarations that `client` tells into `index`, and tells `news` now and then that more are known. Returns whether the list came to its end.
async fn take_declarations(client: &LanguageHostClient, index: &DeclarationIndex, news: &async_channel::Sender<()>) -> bool {
    let known_revision = index.begin();
    let mut answers = client.request_answers(|request_id| MessageToHost::ListDeclarationsRequest(ListDeclarationsRequest { request_id, known_revision }));
    let mut batch_count = 0_usize;
    loop {
        match answers.next().await {
            Ok(MessageFromHost::DeclarationsFoundNotification(batch)) => {
                index.take(batch.files);
                client.take_declarations(answers.request_id());
                batch_count = batch_count.saturating_add(1);
                if batch_count.is_multiple_of(BATCHES_PER_SEARCH) && news.send(()).await.is_err() {
                    return false;
                }
            }
            Ok(MessageFromHost::ListDeclarationsResponse(response)) => {
                index.finish(&response.outcome);
                if let ListDeclarationsOutcome::Failed { message } = &response.outcome {
                    tracing::warn!(message, "the language host could not list the declarations");
                }
                return matches!(response.outcome, ListDeclarationsOutcome::Completed { .. });
            }
            Ok(other) => {
                tracing::warn!(?other, "the language host answered a request for the declarations with something else");
                return false;
            }
            Err(error) => {
                tracing::debug!(%error, "the declarations are not known");
                return false;
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/go_to_all.rs"]
mod tests;
