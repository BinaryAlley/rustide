//! The [`NewProjectDialog`] type.

use std::path::PathBuf;

use gpui::{App, Context, Entity, Subscription};
use rustide_user_interface::{ListRows as _, ListSelection, ModalDialog, SelectionChange, SolutionService, drop_in_background};

use crate::{
    dialog_form::{DialogForm, DialogPurpose},
    dialog_window::DialogWindow,
    kind_filters::KindFilter,
    kind_listings::{DialogListing, KindListings},
    kind_name::KindName,
    kind_page::KindPage,
    kind_request::ListedKinds,
    kind_row::KindRow,
    kind_rows::KindRows,
    project_creation_options::ProjectCreationOptions,
    project_creations::ProjectCreations,
    remembered_choices::{remember_filters, remembered_filters},
};

/// What a command says that needs the dialog.
const NOT_OPEN: &str = "The dialog for new projects is not open.";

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
    /// The kinds that the .NET SDK had the last time, with the folder that had chosen it.
    known_kinds: Option<(PathBuf, ListedKinds)>,
    /// The subscriptions to the solution and to the listings.
    _subscriptions: [Subscription; 2],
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
        ];
        Self {
            solution: solution.clone(),
            creations: creations.clone(),
            listings: listings.clone(),
            options,
            form: None,
            selection: ListSelection::default(),
            window: None,
            known_kinds: None,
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
        let known = this.known_kinds.as_ref().filter(|(known_folder, _)| *known_folder == folder).map(|(_, listed)| listed.clone());
        let listings = this.listings.clone();
        let window = DialogWindow::open(dialog, app).map_err(|error| error.to_string())?;
        let open_solution = this_solution_file(dialog, app);
        let filters = remembered_filters(app);
        dialog.update(app, |opened, context| {
            opened.form = Some(DialogForm::new(purpose, open_solution, KindPage::new(known.as_ref(), filters)));
            opened.window = window;
            opened.select_first(context);
        });
        KindListings::list_for_dialog(&listings, folder, app);
        Ok(())
    }

    /// Closes the dialog. Nothing is created.
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) {
        if self.form.take().is_none() {
            return;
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

    /// Returns whether the user can go on to the next page.
    pub(crate) fn can_go_on(&self) -> bool {
        self.selected_kind().is_some()
    }

    /// Looks for `text` in the kinds and selects the first one that has it (NEWPROJ-014).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn search(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_form()?.kinds.set_search(text);
        self.select_first(context);
        Ok(())
    }

    /// Sets `filter` to `value`, or to its first row, and remembers it (NEWPROJ-015, NEWPROJ-019).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that no kind has the value.
    pub(crate) fn set_filter(&mut self, filter: KindFilter, value: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_form()?.kinds.set_filter(filter, value)?;
        self.take_filters(context)
    }

    /// Empties the search and sets all filters back (NEWPROJ-015).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    pub(crate) fn clear_filters(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open_form()?.kinds.clear();
        self.take_filters(context)
    }

    /// Selects the kind called `name` (NEWPROJ-017).
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open, or that the list does not show the kind.
    pub(crate) fn select_kind(&mut self, name: &KindName, context: &mut Context<'_, Self>) -> Result<(), String> {
        let rows = self.open_form()?.kinds.rows();
        let shown = rows.find(name).filter(|key| rows.position(*key).is_some());
        let key = shown.ok_or_else(|| format!("The list does not show a kind of project called {}.", name.kind))?;
        self.select(Some(key), context);
        Ok(())
    }

    /// Returns the form.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    fn open_form(&mut self) -> Result<&mut DialogForm, String> {
        self.form.as_mut().ok_or_else(|| NOT_OPEN.to_owned())
    }

    /// Remembers the filters that are set now, and selects the first row that they leave.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open.
    fn take_filters(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let filters = self.open_form()?.kinds.filters().clone();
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

    /// Takes over what the .NET SDK has said about its kinds. The selected kind stays, if it is still there.
    fn follow_listing(&mut self, context: &mut Context<'_, Self>) {
        let Some((folder, listing)) = self.listings.read(context).for_dialog() else { return };
        let folder = folder.to_path_buf();
        let selected = self.selected_kind().map(|row| row.name.clone());
        // Only the end of a listing changes something, and it is told once.
        let Some(form) = self.form.as_mut().filter(|form| form.kinds.is_listing() && listing != DialogListing::Running) else { return };
        form.kinds.follow(&listing);
        if let DialogListing::Listed(listed) = listing {
            self.known_kinds = Some((folder, listed));
        }
        let kept = selected.and_then(|name| {
            let rows = self.form.as_ref()?.kinds.rows();
            rows.find(&name).filter(|key| rows.position(*key).is_some())
        });
        match kept {
            Some(key) => self.select(Some(key), context),
            None => self.select_first(context),
        }
    }

    /// Closes the dialog when it adds to a solution that is no longer open.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let open = self.solution.read(context).session().map(|session| session.solution().path().to_path_buf());
        if self.form.as_ref().is_some_and(|form| form.purpose.is_for_open_solution() && form.open_solution != open) {
            self.close(context);
        }
    }

    /// Returns the folder that chooses the .NET SDK for `purpose` (NEWPROJ-057).
    fn sdk_folder(&self, purpose: &DialogPurpose, app: &App) -> PathBuf {
        let open_folder = || self.solution.read(app).session().map(|session| session.solution().folder().to_path_buf());
        let chosen = if purpose.is_for_open_solution() { open_folder() } else { self.options.projects_folder.clone().or_else(open_folder) };
        // Rustide's own folder says nothing about a version, so the newest SDK answers.
        chosen.unwrap_or_else(|| self.options.cache_folder.clone())
    }
}

/// Returns the file of the solution that is open for `dialog`, if one is.
fn this_solution_file(dialog: &Entity<NewProjectDialog>, app: &App) -> Option<PathBuf> {
    let service = &dialog.read(app).solution;
    service.read(app).session().map(|session| session.solution().path().to_path_buf())
}
