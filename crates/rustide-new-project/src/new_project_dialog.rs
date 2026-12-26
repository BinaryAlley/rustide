//! The [`NewProjectDialog`] type.

use std::path::PathBuf;

use gpui::{App, Context, Entity, Subscription, Task};
use rustide_commands::CommandOrigin;
use rustide_platform::PathMap;
use rustide_user_interface::{FileAccess, ListRows as _, ListSelection, ModalDialog, PathDialog, SelectionChange, SolutionService, drop_in_background};
use rustide_workspace::SolutionSession;

use crate::{
    addition_log::AdditionResult,
    dialog_form::{DialogForm, DialogPage, DialogPurpose},
    dialog_window::DialogWindow,
    failure_message::FailureMessage,
    kind_filters::KindFilter,
    kind_listings::{DialogListing, KindListings},
    kind_name::KindName,
    kind_page::KindPage,
    kind_request::ListedKinds,
    kind_row::KindRow,
    kind_rows::KindRows,
    option_page::OptionPage,
    place_page::PlacePage,
    place_question::{PlaceAnswer, PlaceQuestion},
    project_creation_options::ProjectCreationOptions,
    project_creations::ProjectCreations,
    remembered_choices::{remember_filters, remembered_filters},
    wanted_creation::WantedCreation,
};

/// What a command says that needs the dialog.
const NOT_OPEN: &str = "The dialog for new projects is not open.";

/// What a command says that belongs to a page that is not shown.
const NOT_THIS_PAGE: &str = "The dialog for new projects shows another page.";

/// What a command says that would change something while the project is created.
const CREATING: &str = "The project is being created, so nothing can be changed.";

/// The dialog for new projects: what is typed and chosen in it, which its window only draws, and the commands that change it (NEWPROJ-001 to NEWPROJ-046).
/// Without a main window there is no window, and the form is the whole dialog.
#[derive(Debug)]
pub(crate) struct NewProjectDialog {
    /// The open solution.
    solution: Entity<SolutionService>,
    /// What creates the projects.
    creations: Entity<ProjectCreations>,
    /// What asks the .NET SDK for its kinds.
    listings: Entity<KindListings>,
    /// Where the folders are that the application has handed in.
    options: ProjectCreationOptions,
    /// What the dialog is about, while it is open.
    form: Option<DialogForm>,
    /// The selected kind.
    selection: ListSelection<KindRows>,
    /// The window.
    window: Option<ModalDialog>,
    /// The kinds that the .NET SDK had the last time, by the folder that had chosen it.
    known_kinds: PathMap<ListedKinds>,
    /// What is looking at the disk for the second page, while something is.
    looking: Option<Task<()>>,
    /// The number of the creation that the dialog has begun, while it goes on.
    creating: Option<u64>,
    /// The window over the dialog with the message about a failure.
    message: Option<ModalDialog>,
    /// How often the dialog was opened, so that an answer from outside is not given to a later one.
    opening_count: u64,
    /// The subscriptions to the solution, to the listings and to the creations.
    _subscriptions: [Subscription; 3],
}

impl NewProjectDialog {
    /// Creates the dialog, closed, for what is open in `solution`. It lets `listings` ask for the kinds and `creations` create the project.
    pub(crate) fn new(
        solution: &Entity<SolutionService>,
        (creations, listings): (&Entity<ProjectCreations>, &Entity<KindListings>),
        options: ProjectCreationOptions,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let subscriptions = [
            context.observe(solution, |this, _, solution_context| this.follow_solution(solution_context)),
            context.observe(listings, |this, _, listing_context| this.follow_listing(listing_context)),
            context.observe(creations, |this, _, creation_context| {
                this.follow_creation(creation_context);
                this.follow_remembered(creation_context);
            }),
        ];
        Self {
            solution: solution.clone(),
            creations: creations.clone(),
            listings: listings.clone(),
            options,
            form: None,
            selection: ListSelection::default(),
            window: None,
            known_kinds: PathMap::default(),
            looking: None,
            creating: None,
            message: None,
            opening_count: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Opens `dialog` for `purpose` on its first page, or brings it to the front when it is open already.
    ///
    /// # Errors
    ///
    /// Returns why no project can be created now, or why no dialog may open.
    pub(crate) fn open(dialog: &Entity<Self>, purpose: DialogPurpose, app: &mut App) -> Result<(), String> {
        let this = dialog.read(app);
        if this.form.is_some() {
            if let Some(window) = this.window {
                window.bring_to_front(app);
            }
            return Ok(());
        }
        this.creations.read(app).check_can_create(purpose.is_for_open_solution(), app)?;
        let folder = this.sdk_folder(&purpose, app);
        let known = this.known_kinds.get(&folder).cloned();
        let listings = this.listings.clone();
        let window = DialogWindow::open(dialog, app).map_err(|error| error.to_string())?;
        let filters = remembered_filters(app);
        dialog.update(app, |opened, context| {
            let remembered = opened.creations.read(context).places();
            let place = PlacePage::new(&purpose, opened.solution_path(context), remembered, opened.options.projects_folder.as_deref());
            opened.form = Some(DialogForm::new(purpose, KindPage::new(known.as_ref(), filters), place));
            opened.opening_count += 1;
            opened.window = window;
            opened.select_first(context);
        });
        KindListings::list_for_dialog(&listings, folder, app);
        Ok(())
    }

    /// Closes the dialog. Nothing is created: a creation that goes on is cancelled, unless it is too late for that (NEWPROJ-111).
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) {
        if self.form.take().is_none() {
            return;
        }
        self.looking = None;
        if self.creating.take().is_some()
            && let Err(reason) = self.creations.read(context).cancel()
        {
            tracing::debug!(reason, "the dialog for new projects closes, and the project is created all the same");
        }
        if let Some(message) = self.message.take() {
            message.close(context);
        }
        self.listings.read(context).stop_for_dialog();
        drop_in_background(self.selection.clear(), context);
        if let Some(window) = self.window.take() {
            window.close(context);
        }
        context.notify();
    }

    /// Returns what the dialog is about, while it is open.
    pub(crate) const fn form(&self) -> Option<&DialogForm> {
        self.form.as_ref()
    }

    /// Returns the selection of the list of the kinds.
    pub(crate) const fn selection(&self) -> &ListSelection<KindRows> {
        &self.selection
    }

    /// Returns the selected kind, if there is one.
    pub(crate) fn selected_kind(&self) -> Option<&KindRow> {
        let rows = self.form.as_ref()?.kinds.rows();
        rows.row(self.selection.current_selected(rows)?)
    }

    /// Returns whether the user can go on from the page that is shown, to the next one or by creating the project.
    pub(crate) fn can_go_on(&self) -> bool {
        !self.is_creating()
            && self.form.as_ref().is_some_and(|form| match form.page {
                DialogPage::Kind => self.selected_kind().is_some(),
                DialogPage::Place => form.place.is_right(),
                DialogPage::Options => form.place.is_right() && form.options.is_right(),
            })
    }

    /// Returns whether a project is being created from the dialog.
    pub(crate) const fn is_creating(&self) -> bool {
        self.creating.is_some()
    }

    /// Returns whether the page that is shown is the last one for the selected kind: the third, or the second for a kind without any option (NEWPROJ-035).
    pub(crate) fn is_on_last_page(&self) -> bool {
        self.is_on(DialogPage::Options) || (self.is_on(DialogPage::Place) && !self.selected_kind().is_some_and(KindRow::has_options))
    }

    /// Returns whether `page` is shown.
    pub(crate) fn is_on(&self, page: DialogPage) -> bool {
        self.form.as_ref().is_some_and(|form| form.page == page)
    }

    /// Goes on from the first page to the second one (NEWPROJ-020).
    ///
    /// # Errors
    ///
    /// Returns that the first page is not shown, or that no kind is selected.
    pub(crate) fn go_to_place(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Kind)?;
        let row = self.selected_kind().cloned().ok_or("No kind of project is selected.")?;
        let remembered = self.creations.read(context).chosen_options().clone();
        self.page_form(DialogPage::Kind)?.show_place(&row, &remembered);
        self.follow_place(context);
        Ok(())
    }

    /// Goes on from the second page to the options of the kind (NEWPROJ-035).
    ///
    /// # Errors
    ///
    /// Returns that the second page is not shown, that something on it is wrong, or that the kind has no option.
    pub(crate) fn go_to_options(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Place)?;
        if self.is_on_last_page() {
            return Err("This kind of project has no options.".to_owned());
        }
        self.check_can_go_on()?;
        self.page_form(DialogPage::Place)?.page = DialogPage::Options;
        context.notify();
        Ok(())
    }

    /// Goes back to the page before, which is as it was (NEWPROJ-038).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn go_back(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.form_to_change()?;
        form.page = match form.page {
            DialogPage::Kind => return Err(NOT_THIS_PAGE.to_owned()),
            DialogPage::Place => DialogPage::Kind,
            DialogPage::Options => DialogPage::Place,
        };
        context.notify();
        Ok(())
    }

    /// Does `change` to the third page.
    ///
    /// # Errors
    ///
    /// Returns that the page is not shown, or what `change` returns.
    pub(crate) fn change_options(&mut self, change: impl FnOnce(&mut OptionPage) -> Result<(), String>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let result = change(&mut self.page_form(DialogPage::Options)?.options);
        // Also when it was refused, so that a box in which something else was typed shows again what counts.
        context.notify();
        result
    }

    /// Begins to create what the pages say (NEWPROJ-040). What is refused at once is also shown as a message.
    ///
    /// # Errors
    ///
    /// Returns that the last page is not shown or that something is wrong on it, or why nothing can be created now.
    pub(crate) fn create(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let wanted = self.wanted()?;
        self.close_message_window(context);
        match ProjectCreations::create(&self.creations.clone(), wanted, context) {
            Ok(number) => {
                self.creating = Some(number);
                context.notify();
                Ok(())
            }
            Err(reason) => {
                self.fail(reason.clone(), context);
                Err(reason)
            }
        }
    }

    /// Closes the message about a failure.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn close_message(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.form.as_ref().ok_or(NOT_OPEN)?.failure.is_none() {
            return Err("There is no message.".to_owned());
        }
        self.close_message_window(context);
        context.notify();
        Ok(())
    }

    /// Does `change` to the second page, and looks at everything on it again (NEWPROJ-027).
    ///
    /// # Errors
    ///
    /// Returns that the page is not shown, or what `change` returns.
    pub(crate) fn change_place(&mut self, change: impl FnOnce(&mut PlacePage) -> Result<(), String>, context: &mut Context<'_, Self>) -> Result<(), String> {
        change(&mut self.page_form(DialogPage::Place)?.place)?;
        self.follow_place(context);
        Ok(())
    }

    /// Makes `location` the location.
    ///
    /// # Errors
    ///
    /// Returns that the second page is not shown.
    pub(crate) fn set_location(&mut self, location: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let set = |place: &mut PlacePage| {
            place.set_location(location);
            Ok(())
        };
        self.change_place(set, context)
    }

    /// Asks the user for the location with the dialog of the operating system.
    ///
    /// # Errors
    ///
    /// Returns that the second page is not shown.
    pub(crate) fn choose_location(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Place)?;
        let (dialog, opening) = (context.weak_entity(), self.opening_count);
        PathDialog::Folder("Select Folder").ask(context, move |folder, app| {
            let taken = dialog.update(app, |this, dialog_context| {
                // Who has closed the dialog meanwhile, or gone back in it, does not want the folder any more.
                if this.opening_count == opening && this.is_on(DialogPage::Place) {
                    let location = folder.to_string_lossy();
                    this.set_location(&location, dialog_context)
                } else {
                    Ok(())
                }
            });
            taken.unwrap_or(Ok(()))
        });
        Ok(())
    }

    /// Looks for `text` in the kinds and selects the first one that has it (NEWPROJ-014).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn search(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Kind)?.kinds.set_search(text);
        self.select_first(context);
        Ok(())
    }

    /// Sets `filter` to `value`, or to its first row, and remembers it (NEWPROJ-015, NEWPROJ-019).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that no kind has the value.
    pub(crate) fn set_filter(&mut self, filter: KindFilter, value: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Kind)?.kinds.set_filter(filter, value)?;
        self.take_filters(context)
    }

    /// Empties the search and sets all filters back (NEWPROJ-015).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn clear_filters(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Kind)?.kinds.clear();
        self.take_filters(context)
    }

    /// Selects the kind called `name` (NEWPROJ-017).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that the list does not show the kind.
    pub(crate) fn select_kind(&mut self, name: &KindName, context: &mut Context<'_, Self>) -> Result<(), String> {
        let rows = self.page_form(DialogPage::Kind)?.kinds.rows();
        let shown = rows.find(name).filter(|key| rows.position(*key).is_some());
        let key = shown.ok_or_else(|| format!("The list does not show a kind of project called {}.", name.kind))?;
        self.select(Some(key), context);
        Ok(())
    }

    /// Returns the rows of the kinds used last, as far as the .NET SDK offers them now (NEWPROJ-112).
    pub(crate) fn used_kinds(&self, app: &App) -> KindRows {
        self.form.as_ref().map_or_default(|form| form.kinds.rows().only(self.creations.read(app).used_kinds().names()))
    }

    /// Selects the kind called `name`, which is one of those used last. When the search or the filters hide it, they are set back (NEWPROJ-112).
    ///
    /// # Errors
    ///
    /// Returns that the first page is not shown, or that the kind is not one of those used last.
    pub(crate) fn select_used_kind(&mut self, name: &KindName, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.page_form(DialogPage::Kind)?;
        let used = self.used_kinds(context);
        let key = used.find(name).filter(|key| used.position(*key).is_some());
        let key = key.ok_or_else(|| format!("No kind of project called {} is among those used last.", name.kind))?;
        if self.page_form(DialogPage::Kind)?.kinds.rows().position(key).is_none() {
            self.clear_filters(context)?;
        }
        self.select(Some(key), context);
        Ok(())
    }

    /// Returns the form for a command that changes it.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that a project is being created from it.
    fn form_to_change(&mut self) -> Result<&mut DialogForm, String> {
        let is_creating = self.is_creating();
        let form = self.form.as_mut().ok_or(NOT_OPEN)?;
        if is_creating { Err(CREATING.to_owned()) } else { Ok(form) }
    }

    /// Returns the form for a command of `page`.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::form_to_change`] does, or that the dialog shows another page.
    fn page_form(&mut self, page: DialogPage) -> Result<&mut DialogForm, String> {
        let form = self.form_to_change()?;
        if form.page == page { Ok(form) } else { Err(NOT_THIS_PAGE.to_owned()) }
    }

    /// Checks that the user can go on from the page that is shown.
    ///
    /// # Errors
    ///
    /// Returns that something on it is wrong.
    fn check_can_go_on(&self) -> Result<(), String> {
        if self.can_go_on() { Ok(()) } else { Err("Something on this page is wrong or missing, or the disk is still being asked about it.".to_owned()) }
    }

    /// Returns what the pages say that is to be created.
    ///
    /// # Errors
    ///
    /// Returns that the last page is not shown, or that something on it is wrong.
    fn wanted(&mut self) -> Result<WantedCreation, String> {
        self.form_to_change()?;
        if !self.is_on_last_page() {
            return Err(NOT_THIS_PAGE.to_owned());
        }
        self.check_can_go_on()?;
        let form = self.form.as_ref().ok_or(NOT_OPEN)?;
        let wanted = form.place.wanted().cloned().ok_or(NOT_THIS_PAGE)?;
        // A kind without anything to choose on the third page can still have options that are not shown, and none of them was chosen.
        Ok(if form.page == DialogPage::Options { wanted.with_choices(form.options.framework(), form.options.chosen_options()) } else { wanted })
    }

    /// Shows `message` about a failure in a window over the dialog, and asks the disk about the place again (NEWPROJ-111).
    fn fail(&mut self, message: String, context: &mut Context<'_, Self>) {
        self.close_message_window(context);
        if let Some(form) = self.form.as_mut() {
            form.failure = Some(message.clone());
            self.message = FailureMessage::open(message, context).unwrap_or_else(|error| {
                tracing::warn!(%error, "the message about a project that could not be created cannot be shown");
                None
            });
        }
        self.follow_place(context);
    }

    /// Closes the window with the message about a failure, if it is open, and forgets the message.
    fn close_message_window(&mut self, context: &mut Context<'_, Self>) {
        if let Some(form) = self.form.as_mut() {
            form.failure = None;
        }
        if let Some(message) = self.message.take() {
            message.close(context);
        }
    }

    /// Follows the creation that the dialog has begun to its end: the dialog closes, or is as before (NEWPROJ-040, NEWPROJ-111).
    fn follow_creation(&mut self, context: &mut Context<'_, Self>) {
        let Some(number) = self.creating else { return };
        // The dialog belongs to a person, who reads everything.
        let ending = self.creations.read(context).log().ending(number).map(|(result, message)| (result, message.text().to_owned()));
        let Some((result, message)) = ending else { return };
        self.creating = None;
        match result {
            AdditionResult::Succeeded => self.close(context),
            AdditionResult::Failed => self.fail(message, context),
            AdditionResult::Cancelled | AdditionResult::Running => self.follow_place(context),
        }
    }

    /// Takes over what the creations remember now, which can come late from its file (NEWPROJ-113).
    fn follow_remembered(&mut self, context: &mut Context<'_, Self>) {
        let is_creating = self.is_creating();
        let Some(form) = self.form.as_mut().filter(|_| !is_creating) else { return };
        // The kinds used last can be others too.
        context.notify();
        if form.place.follow_remembered(self.creations.read(context).places()) {
            self.follow_place(context);
        }
    }

    /// Looks at everything on the second page again after a change, and asks the disk about it in the background (NEWPROJ-106). While a project is created that
    /// waits, since the project itself is in the way then.
    fn follow_place(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let is_creating = self.is_creating();
        let Some(form) = self.form.as_mut().filter(|_| !is_creating) else { return };
        form.place.check(self.solution.read(context).session().map(SolutionSession::solution));
        form.show_wrong_place();
        // One look goes on at a time: when it ends, it goes on with what there is to ask then.
        if self.looking.is_none()
            && let Some(question) = form.place.question()
        {
            self.looking = Some(Self::look(question, context));
        }
    }

    /// Asks the disk `question` in the background, and then whatever the page has to ask next, until that is nothing.
    fn look(mut question: PlaceQuestion, context: &Context<'_, Self>) -> Task<()> {
        // The dialog belongs to a person, whoever is behind the change.
        let access = FileAccess::of(context, CommandOrigin::User);
        context.spawn(async move |this, app| {
            loop {
                let (asked, asking) = (question.clone(), access.clone());
                let answer = app.background_executor().spawn(async move { asked.ask(&asking) }).await;
                let Ok(Some(next)) = this.update(app, |dialog, answer_context| dialog.take_answer(&question, answer, answer_context)) else { return };
                question = next;
            }
        })
    }

    /// Takes over the `answer` to `question`, unless the page has changed meanwhile, and returns what the disk has to be asked next.
    fn take_answer(&mut self, question: &PlaceQuestion, answer: PlaceAnswer, context: &mut Context<'_, Self>) -> Option<PlaceQuestion> {
        let form = self.form.as_mut()?;
        if form.place.question().as_ref() == Some(question) {
            form.place.take_answer(answer, self.solution.read(context).session().map(SolutionSession::solution));
            form.show_wrong_place();
            context.notify();
        }
        let next = form.place.question();
        if next.is_none() {
            self.looking = None;
        }
        next
    }

    /// Remembers the filters that are set now, and selects the first row that they leave.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    fn take_filters(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let filters = self.page_form(DialogPage::Kind)?.kinds.filters().clone();
        remember_filters(filters, context);
        self.select_first(context);
        Ok(())
    }

    /// Selects the first row of the list, or none when it has none.
    fn select_first(&mut self, context: &mut Context<'_, Self>) {
        let first = self.form.as_ref().and_then(|form| form.kinds.rows().key_at(0));
        self.select(first, context);
    }

    /// Selects the row `key` of the list, or none.
    fn select(&mut self, key: Option<usize>, context: &mut Context<'_, Self>) {
        let rows = self.form.as_ref().map_or_default(|form| form.kinds.rows().clone());
        let before = match key {
            Some(chosen) => self.selection.select(&rows, chosen, SelectionChange::Only),
            None => self.selection.clear(),
        };
        drop_in_background(before, context);
        context.notify();
    }

    /// Takes over what the .NET SDK has said about its kinds. The selected kind stays, if it is still there. Otherwise the first page is shown, where one can
    /// choose another (NEWPROJ-108).
    fn follow_listing(&mut self, context: &mut Context<'_, Self>) {
        let Some((folder, listing)) = self.listings.read(context).for_dialog() else { return };
        let folder = folder.to_path_buf();
        let selected = self.selected_kind().map(|row| row.name.clone());
        // Only the end of a listing changes something, and it is told once.
        let Some(form) = self.form.as_mut().filter(|form| form.kinds.is_listing() && listing != DialogListing::Running) else { return };
        form.kinds.follow(&listing);
        if let DialogListing::Listed(listed) = listing {
            self.known_kinds.insert(&folder, listed);
        }
        let kept = selected.and_then(|name| {
            let rows = self.form.as_ref()?.kinds.rows();
            rows.find(&name).filter(|key| rows.position(*key).is_some())
        });
        if let Some(key) = kept {
            self.select(Some(key), context);
            self.follow_kind(context);
            return;
        }
        if let Some(shown) = self.form.as_mut() {
            shown.page = DialogPage::Kind;
        }
        self.select_first(context);
    }

    /// Takes over what the .NET SDK says now about the chosen kind on the pages after the first one.
    fn follow_kind(&mut self, context: &Context<'_, Self>) {
        let Some(row) = self.selected_kind().cloned() else { return };
        let remembered = self.creations.read(context).chosen_options();
        let Some(form) = self.form.as_mut().filter(|form| form.page != DialogPage::Kind) else { return };
        form.options.set_kind(&row, remembered);
        if form.page == DialogPage::Options && !row.has_options() {
            form.page = DialogPage::Place;
        }
    }

    /// Follows the solution when another one is open or none. A dialog that adds to the one before closes, and one for a new solution stays (NEWPROJ-108).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let open = self.solution_path(context);
        let Some(form) = self.form.as_mut().filter(|form| form.place.open_solution() != open.as_deref()) else { return };
        if form.purpose.is_for_open_solution() {
            self.close(context);
        } else {
            form.set_open_solution(open);
            self.follow_place(context);
        }
    }

    /// Returns the file of the open solution, if one is open.
    fn solution_path(&self, app: &App) -> Option<PathBuf> {
        self.solution.read(app).session().map(|session| session.solution().path().to_path_buf())
    }

    /// Returns the folder that chooses the .NET SDK for `purpose` (NEWPROJ-057).
    fn sdk_folder(&self, purpose: &DialogPurpose, app: &App) -> PathBuf {
        let open_folder = || self.solution.read(app).session().map(|session| session.solution().folder().to_path_buf());
        let last_place = || self.creations.read(app).places().locations().first().map(PathBuf::from);
        let for_new = || last_place().or_else(|| self.options.projects_folder.clone()).or_else(open_folder);
        let chosen = if purpose.is_for_open_solution() { open_folder() } else { for_new() };
        // Rustide's own folder says nothing about a version, so the newest SDK answers.
        chosen.unwrap_or_else(|| self.options.cache_folder.clone())
    }
}
