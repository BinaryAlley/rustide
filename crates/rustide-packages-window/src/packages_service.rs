//! The [`PackagesService`] type and the registration of the feature (specs/packages/nuget-window.md).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, Global};
use rustide_user_interface::{
    CommandDispatcher, DocumentEntry, DocumentWell, DocumentWellEvent, ExitWork, FileAccess, RegistrationError, SolutionService, register_exit_work,
};

use crate::{
    package_host::PackageHost, packages_commands::register_commands, packages_document::PackagesDocument, packages_options::PackagesOptions,
    packages_permission::register_packages_permission, packages_states::register_states, packages_window::PackagesWindow,
};

/// How long Rustide waits for what was chosen to be written when it exits.
const EXIT_PATIENCE: Duration = Duration::from_secs(2);

/// Why no window can be opened.
const NO_SOLUTION: &str = "No solution is open.";

/// The open NuGet windows, and the one among them that the commands act on: the one that was in front last.
#[derive(Debug)]
pub struct PackagesService {
    /// The host that all windows ask.
    host: Entity<PackageHost>,
    /// The solution with the projects.
    solution: Entity<SolutionService>,
    /// The documents of the main window.
    documents: Entity<DocumentWell>,
    /// The open windows, the one that was in front last at the end.
    windows: Vec<Entity<PackagesWindow>>,
    /// The number of the window opened last.
    last_number: u64,
    /// Differs once the solution of the windows is closed.
    closing_count: u64,
}

/// The service of this application, for the commands that ask whether a window is open.
struct MainPackagesService(Entity<PackagesService>);

impl Global for MainPackagesService {}

/// Adds the NuGet windows to `app`: their commands, their states and the permission for agents. They open in `documents` for the projects of `solution`, and
/// ask a host that is started as `options` say.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_packages_window(
    app: &mut App,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
    options: &PackagesOptions,
) -> Result<Entity<PackagesService>, RegistrationError> {
    register_packages_permission(app)?;
    let host = app.new(|context| PackageHost::new(Arc::clone(&options.connect), context));
    let service = app.new(|context| PackagesService::new(host, solution.clone(), documents.clone(), context));
    app.set_global(MainPackagesService(service.clone()));
    register_commands(app, &service)?;
    register_states(app, &service)?;
    let ending = service.clone();
    let finish = Rc::new(move |exiting_app: &mut App| {
        let host = ending.read(exiting_app).host.clone();
        let written = host.update(exiting_app, PackageHost::finish);
        exiting_app.background_spawn(async move {
            written.await;
            Ok(())
        })
    });
    register_exit_work(app, ExitWork { name: "NuGet windows", limit: EXIT_PATIENCE, finish })?;
    Ok(service)
}

impl PackagesService {
    /// Creates the service without a window.
    fn new(host: Entity<PackageHost>, solution: Entity<SolutionService>, documents: Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        context.subscribe(&documents, |this, _, event: &DocumentWellEvent, event_context| this.follow(event, event_context)).detach();
        context.observe(&solution, |this, _, solution_context| this.follow_solution(solution_context)).detach();
        let closing_count = solution.read(context).closing_count();
        Self { host, solution, documents, windows: Vec::new(), last_number: 0, closing_count }
    }

    /// Returns whether a NuGet window is open in `app`.
    pub(crate) fn is_window_open(app: &App) -> bool {
        app.try_global::<MainPackagesService>().is_some_and(|main| !main.0.read(app).windows.is_empty())
    }

    /// Returns the window that the commands act on, if one is open.
    pub(crate) fn current(&self) -> Option<&Entity<PackagesWindow>> {
        self.windows.last()
    }

    /// Opens the window of the project at `named`, or of the only project, or puts it in front when it is open already (NUGET-001).
    ///
    /// # Errors
    ///
    /// Returns that there is no such project, or that an agent may not use it.
    pub(crate) fn open(&mut self, named: Option<PathBuf>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (project, folder) = self.project_of(named, context)?;
        FileAccess::now(context).check(&project, None)?;
        if let Some(open) = self.windows.iter().find(|window| window.read(context).project() == project) {
            let path = open.read(context).path().to_path_buf();
            let origin = CommandDispatcher::origin(context);
            open.clone().update(context, |window, window_context| window.used_by(origin, window_context));
            return self.documents.update(context, |well, well_context| well.activate(&path, well_context)).map_err(|error| error.to_string());
        }
        self.host.update(context, |host, host_context| host.begin(folder.to_string_lossy().into_owned(), host_context));
        self.last_number = self.last_number.saturating_add(1);
        let path = PathBuf::from(format!("nuget:{}", self.last_number));
        let origin = CommandDispatcher::origin(context);
        let (host, solution) = (self.host.clone(), self.solution.clone());
        let window = context.new(|window_context| PackagesWindow::new(path, project, (&host, &solution), origin, window_context));
        self.windows.push(window.clone());
        let view = context.new(|view_context| PackagesDocument::new(&window, view_context));
        let entry = DocumentEntry::new(&view, context);
        self.documents.update(context, |well, well_context| well.open(entry, well_context));
        context.notify();
        Ok(())
    }

    /// Returns the project at `named`, or the only one, with the folder of its solution.
    fn project_of(&self, named: Option<PathBuf>, app: &App) -> Result<(PathBuf, PathBuf), String> {
        let solution = self.solution.read(app).session().ok_or(NO_SOLUTION)?.solution();
        let folder = solution.folder().to_path_buf();
        let mut projects = solution.project_paths().into_iter().map(|path| AsRef::<Path>::as_ref(&path).to_path_buf());
        let project = match named {
            Some(named) => {
                // Joining an absolute path gives that path. Collecting the parts makes the separators the same.
                let wanted: PathBuf = folder.join(named).components().collect();
                projects.find(|path| path.components().collect::<PathBuf>() == wanted).ok_or("The solution has no project with this file.")?
            }
            None => {
                let first = projects.next().ok_or("The solution has no project.")?;
                if projects.next().is_some() {
                    return Err("The solution has several projects, so the argument project has to say which one is meant.".to_owned());
                }
                first
            }
        };
        Ok((project, folder))
    }

    /// Follows which document is in front, and forgets the window of a closed one. With the last one the host ends (NUGET-046).
    fn follow(&mut self, event: &DocumentWellEvent, context: &mut Context<'_, Self>) {
        match event {
            DocumentWellEvent::Activated(path) => {
                if let Some(place) = self.place_of(path, context) {
                    let window = self.windows.remove(place);
                    self.windows.push(window);
                    context.notify();
                }
            }
            DocumentWellEvent::Closed(path) => {
                if let Some(place) = self.place_of(path, context) {
                    self.windows.remove(place);
                    self.end_unneeded_host(context);
                    context.notify();
                }
            }
            // A NuGet window has no text, so it never becomes that of a file.
            DocumentWellEvent::ChangesDiscarded(_) | DocumentWellEvent::ChangedOnDisk(_) | DocumentWellEvent::PathChanged { .. } => {}
        }
    }

    /// Closes the windows whose project is gone: all of them when the solution was closed (NUGET-070).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        if self.windows.is_empty() {
            self.closing_count = self.solution.read(context).closing_count();
            return;
        }
        let solution = self.solution.read(context);
        let is_other = solution.closing_count() != self.closing_count;
        self.closing_count = solution.closing_count();
        let has_project = |window: &Entity<PackagesWindow>| {
            !is_other && solution.session().is_some_and(|session| session.project_state(window.read(context).project()).is_some())
        };
        let gone: Vec<PathBuf> = self.windows.iter().filter(|window| !has_project(window)).map(|window| window.read(context).path().to_path_buf()).collect();
        // The windows go at once, so that no command acts on one whose tab is about to close.
        self.windows.retain(|window| !gone.iter().any(|path| window.read(context).path() == path));
        for path in gone {
            if let Err(error) = self.documents.update(context, |well, well_context| well.close(&path, well_context)) {
                tracing::debug!(%error, "the tab of a NuGet window was closed already");
            }
        }
        self.end_unneeded_host(context);
        context.notify();
    }

    /// Ends the host when no window is open.
    fn end_unneeded_host(&self, context: &mut Context<'_, Self>) {
        if self.windows.is_empty() {
            self.host.update(context, PackageHost::end);
        }
    }

    /// Returns the place of the window whose document is `path`, if it is one of this service.
    fn place_of(&self, path: &Path, app: &App) -> Option<usize> {
        self.windows.iter().position(|window| window.read(app).path() == path)
    }
}
