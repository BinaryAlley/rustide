//! The [`ProjectPropertiesService`] type and the registration of the feature (specs/projects/project-properties.md).

use std::{
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Context, Entity};
use rustide_platform::is_same_path;
use rustide_user_interface::{
    DocumentEntry, DocumentWell, DocumentWellEvent, FileAccess, OUTSIDE_PROJECT, ProjectUsedLast, RegistrationError, SelectedProject, SolutionService,
    StateRegistry,
};
use rustide_workspace::{NodeKey, ProjectKind, ProjectState, SolutionSession};
use serde_json::{Value, json};

use crate::{
    properties_commands::register_commands,
    properties_document::PropertiesDocument,
    properties_page::{PagePlace, PropertiesPage},
};

/// The state with the open pages (PROJPROP-050).
const PAGES_STATE: &str = "project-properties.pages";

/// Why there is no page to act on.
const NOT_OPEN: &str = "The properties of no project are open.";

/// Checks that the project at `project` is no container project, for which no row of the page would do anything (PROJPROP-051).
///
/// # Errors
///
/// Returns, as a sentence, that it is one.
pub(crate) fn check_has_page(project: &Path) -> Result<(), String> {
    if ProjectKind::is_container_project(project) {
        let name = project.file_stem().unwrap_or_default().to_string_lossy();
        return Err(format!("{name} is a container project, whose properties Rustide cannot show. Edit the project file instead."));
    }
    Ok(())
}

/// The open pages with the properties of projects.
pub struct ProjectPropertiesService {
    /// The solution whose projects have pages.
    solution: Entity<SolutionService>,
    /// The documents of the main window.
    documents: Entity<DocumentWell>,
    /// What the open pages show, the one that was in front last at the end.
    pages: Vec<Entity<PropertiesPage>>,
    /// Pages that were closed while a change was not written yet. They live until it is (PROJPROP-030).
    closing: Vec<Entity<PropertiesPage>>,
    /// The number of the page opened last.
    last_number: u64,
}

/// Adds the pages with the properties of projects to `app`: their commands with the row in the Project menu, and their state. They open in `documents` for the
/// projects of `solution`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_project_properties(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
) -> Result<Entity<ProjectPropertiesService>, RegistrationError> {
    let service = app.new(|context| ProjectPropertiesService::new(solution.clone(), documents.clone(), context));
    register_commands(app, &service)?;
    let read = service.clone();
    StateRegistry::register(
        app,
        PAGES_STATE,
        "The open pages with the properties of projects, the one that was in front last at the end: that is the one the commands act on when they name no project. Each has its project file; the message in place of the rows, if there is one; whether the file cannot be read; whether a change is being written, and how the last ones went, by number; why it is not known what MSBuild makes of the file; why the last change of a property was not made; the text that is searched for, which keeps only the properties that have it in their name or description; the section it was asked to scroll to; and the properties in the order shown. Each property has the identifier and the name by which the commands call it, its category, section and description, the entries of its list, why it can be changed only in the file, a note, whether it can vary and be reset, and its values: one, or one for each configuration or platform. A value is what is written, what that comes to when it is something else, what its control shows, whether the project file sets it, the other file or the condition it comes from, and the text that is typed and not accepted yet. The global usings are a table of their own: whether the imported ones show, what is typed for a new one, and the usings, each with its alias, whether it is static, whether the project file names it, whether it can be changed here, and a note.",
        Rc::new(move |reader_app| read.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    Ok(service)
}

impl fmt::Debug for ProjectPropertiesService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pages = self.pages.len();
        formatter.debug_struct("ProjectPropertiesService").field("pages", &pages).field("closing", &self.closing.len()).finish_non_exhaustive()
    }
}

impl ProjectPropertiesService {
    /// Creates the service, whose pages open in `documents` for the projects of `solution`.
    fn new(solution: Entity<SolutionService>, documents: Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        context.subscribe(&documents, |this, _, event: &DocumentWellEvent, event_context| this.follow(event, event_context)).detach();
        context.observe(&solution, |this, _, observer_context| this.follow_solution(observer_context)).detach();
        Self { solution, documents, pages: Vec::new(), closing: Vec::new(), last_number: 0 }
    }

    /// Opens the page of `project`, or puts it in front when it is open (PROJPROP-001).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that no solution is open, or that the page cannot be put in front.
    pub(crate) fn open(&mut self, project: PathBuf, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(page) = self.page_of(&project, context) {
            let id = page.read(context).place().id.clone();
            return self.documents.update(context, |well, well_context| well.activate(&id, well_context)).map_err(|error| error.to_string());
        }
        let solution = self.solution.read(context).session().map(|session| session.solution().path().to_path_buf());
        let solution = solution.ok_or_else(|| "There is no open solution.".to_owned())?;
        self.last_number = self.last_number.saturating_add(1);
        let place = PagePlace { id: PathBuf::from(format!("project-properties:{}", self.last_number)), project, solution };
        let page = context.new(|page_context| PropertiesPage::new(place, self.solution.clone(), self.documents.clone(), page_context));
        context.observe(&page, |this, _, observer_context| this.let_go(observer_context)).detach();
        self.pages.push(page.clone());
        let view = context.new(|view_context| PropertiesDocument::new(&page, view_context));
        let entry = DocumentEntry::new(&view, context);
        self.documents.update(context, |well, well_context| well.open(entry, well_context));
        context.notify();
        Ok(())
    }

    /// Returns the open page of `project`.
    fn page_of(&self, project: &Path, app: &App) -> Option<Entity<PropertiesPage>> {
        self.pages.iter().find(|page| is_same_path(&page.read(app).place().project, project)).cloned()
    }

    /// Returns the page that a command acts on, for the project that `named` names or for the one in front last. An agent gets none outside its folders.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why there is none.
    pub(crate) fn page(&self, named: Option<&str>, app: &App) -> Result<Entity<PropertiesPage>, String> {
        let page = match named {
            None => self.pages.last().cloned(),
            Some(_) => self.page_of(&self.project(named, app)?, app),
        };
        let page = page.ok_or_else(|| NOT_OPEN.to_owned())?;
        FileAccess::now(app).check(&page.read(app).place().project, None)?;
        Ok(page)
    }

    /// Returns the project file that `named` names, by its path or its name, or the current one: that of the item selected last, of the document in front, or
    /// the only one.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why there is none, or why whoever asks may not use it.
    pub(crate) fn project(&self, named: Option<&str>, app: &App) -> Result<PathBuf, String> {
        let project = match named {
            Some(name) => {
                let solution = self.solution.read(app);
                let session = solution.session().ok_or_else(|| "There is no open solution.".to_owned())?;
                let access = FileAccess::now(app);
                let is_meant = |path: &PathBuf| {
                    let is_named = path.file_stem().is_some_and(|stem| stem.to_string_lossy().eq_ignore_ascii_case(name));
                    access.check(path, None).is_ok() && (is_named || is_same_path(path, Path::new(name)))
                };
                session.solution().project_paths().into_iter().find(is_meant).ok_or_else(|| format!("The solution has no project \"{name}\"."))?
            }
            None => self.current_project(app).ok_or_else(|| "No project is selected.".to_owned())?,
        };
        FileAccess::now(app).check(&project, None)?;
        self.check_not_unloaded(&project, app)?;
        check_has_page(&project)?;
        Ok(project)
    }

    /// Returns whether there is a current project and it has a page (PROJPROP-051).
    pub(crate) fn can_open(&self, app: &App) -> bool {
        self.current_project(app).is_some_and(|project| check_has_page(&project).is_ok())
    }

    /// Checks that the user has not unloaded the project at `project`, of which nothing can be shown then (SECTX-058).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that they have.
    fn check_not_unloaded(&self, project: &Path, app: &App) -> Result<(), String> {
        if self.solution.read(app).session().is_some_and(|session| session.is_unloaded(project)) {
            let name = project.file_stem().unwrap_or_default().to_string_lossy();
            return Err(format!("{name} is unloaded, so its properties cannot be shown. Reload the project first."));
        }
        Ok(())
    }

    /// Returns the project that the user works with (PROJPROP-001).
    pub(crate) fn current_project(&self, app: &App) -> Option<PathBuf> {
        let solution = self.solution.read(app);
        let session = solution.session()?;
        let is_known = |path: &PathBuf| session.project_state(path).is_some();
        let selected = ProjectUsedLast::of_selected_item(app).map(Path::to_path_buf).filter(is_known);
        selected.or_else(|| self.project_in_front(app)).or_else(|| SelectedProject::now(app).map(Path::to_path_buf).filter(is_known)).or_else(|| {
            let mut projects = session.solution().project_paths();
            if projects.len() == 1 { projects.pop() } else { None }
        })
    }

    /// Returns the project of the document in front, or the one whose page that is.
    fn project_in_front(&self, app: &App) -> Option<PathBuf> {
        let front = self.documents.read(app).active()?.path().to_path_buf();
        if let Some(page) = self.pages.iter().find(|page| page.read(app).place().id == front) {
            return Some(page.read(app).place().project.clone());
        }
        let tree = self.solution.read(app).tree()?;
        tree.node(tree.project_of(&front)?)?.path().cloned()
    }

    /// Returns the project whose own row in the Solution Explorer `key` names, or the selected one when that is a project (PROJPROP-001).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that it is no project.
    pub(crate) fn project_of_node(&self, key: Option<&str>, app: &App) -> Result<PathBuf, String> {
        let not_a_project = || "Only the properties of projects can be shown. Select a project.".to_owned();
        // The selected project can be one of the solution before.
        let projects = self.solution.read(app).session().map_or_default(|session| session.solution().project_paths());
        let selected = SelectedProject::now(app);
        let is_meant = |path: &PathBuf| match key {
            None => selected.is_some_and(|own| is_same_path(own, path)),
            Some(wanted) => NodeKey::of_project(path).to_string() == wanted,
        };
        let project = projects.into_iter().find(is_meant).ok_or_else(not_a_project)?;
        FileAccess::now(app).check(&project, None)?;
        self.check_not_unloaded(&project, app)?;
        check_has_page(&project)?;
        Ok(project)
    }

    /// Follows what happens to the documents.
    fn follow(&mut self, event: &DocumentWellEvent, context: &mut Context<'_, Self>) {
        match event {
            DocumentWellEvent::Activated(path) => {
                if let Some(place) = self.pages.iter().position(|page| page.read(context).place().id == *path) {
                    let page = self.pages.remove(place);
                    self.pages.push(page);
                    context.notify();
                }
            }
            DocumentWellEvent::Closed(path) => {
                if let Some(place) = self.pages.iter().position(|page| page.read(context).place().id == *path) {
                    let page = self.pages.remove(place);
                    // What is typed counts also when the page closes (PROJPROP-030).
                    page.update(context, PropertiesPage::accept_typed);
                    self.closing.push(page);
                    self.let_go(context);
                }
            }
            DocumentWellEvent::ChangedOnDisk(paths) => {
                for page in self.pages.clone() {
                    page.update(context, |this, page_context| this.follow_changes(paths, page_context));
                }
            }
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::PathChanged { .. } => {}
        }
    }

    /// Lets the closed pages go that have nothing left to write.
    fn let_go(&mut self, context: &mut Context<'_, Self>) {
        self.closing.retain(|page| page.read(context).is_busy());
        context.notify();
    }

    /// Closes the page of each project that the solution does not have any more, or that the user has unloaded (SECTX-057).
    fn follow_solution(&self, context: &mut Context<'_, Self>) {
        let solution = self.solution.read(context);
        let is_there = |session: &SolutionSession, project: &Path| session.project_state(project).is_some_and(|state| *state != ProjectState::Unloaded);
        let is_gone = |page: &&Entity<PropertiesPage>| {
            let place = page.read(context).place();
            !solution.session().is_some_and(|session| session.solution().path() == place.solution && is_there(session, &place.project))
        };
        let gone: Vec<PathBuf> = self.pages.iter().filter(is_gone).map(|page| page.read(context).place().id.clone()).collect();
        for id in gone {
            if let Err(error) = self.documents.update(context, |well, well_context| well.close(&id, well_context)) {
                tracing::warn!(%error, "the page of a project that is gone stays open");
            }
        }
    }

    /// Returns the open pages for whoever reads now. Of a project outside the folders of an agent it learns nothing.
    fn state(&self, app: &App) -> Value {
        let access = FileAccess::now(app);
        let page_state = |page: &Entity<PropertiesPage>| {
            let page = page.read(app);
            if access.check(&page.place().project, None).is_ok() {
                page.state()
            } else {
                json!({ "path": page.place().id.to_string_lossy(), "project": OUTSIDE_PROJECT })
            }
        };
        json!({ "pages": self.pages.iter().map(page_state).collect::<Vec<Value>>() })
    }
}
