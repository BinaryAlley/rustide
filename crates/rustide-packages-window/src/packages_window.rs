//! The [`PackagesWindow`] type.

use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{App, Context, Entity, Task};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_host_protocol::{MessageFromHost, PackageFailure, PackageIdentity, PackageMessageLimits, PackageSource, PackageText};
use rustide_platform::{is_same_path, normalize_lexically};
use rustide_user_interface::{EarlierTexts, FileAccess, SolutionService, SolutionState};
use rustide_workspace::{LoadedProject, ProjectState, RememberedPackageChoices};

use crate::{
    installed_packages::{InstalledEntry, InstalledPackages},
    package_answers::{read_details, read_found, read_installed, read_news, read_picture, read_versions, read_words},
    package_change_run::{NOT_CHANGING, PackageChangeRun},
    package_host::PackageHost,
    package_news::PackageNews,
    package_page::{DetailsPage, PackagePage},
    package_pictures::{PackagePictures, WantedPicture},
    package_question::PackageQuestion,
    package_rows::{PackageGroup, PackageRow},
    package_search::{PackageSearch, SearchKey},
    package_selection::{Loaded, PackageSelection},
    package_trouble::PackageTrouble,
    package_version_number::PackageVersionNumber,
    packages_states::is_told_package,
    packages_view_commands::PackagesDrawing,
    planned_change::ChangeKind,
    possible_changes::{ButtonAnswer, ChangeBasis, PossibleChanges},
    solution_change::{lagging_uses, solution_changes},
    solution_listing::{ProjectTrouble, SolutionListing},
    solution_packages::SolutionPackages,
};

/// How long the search text has to stay as it is before the sources are asked (NUGET-070).
const TYPING_PAUSE: Duration = Duration::from_millis(300);

/// Why a package cannot be selected.
pub(crate) const NOT_LISTED: &str = "The page has no package with this name.";

/// Why a command cannot act on a package.
pub(crate) const NOTHING_SELECTED: &str = "No package is selected.";

/// What a NuGet window is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackagesSubject {
    /// The project with this file.
    Project(PathBuf),
    /// All projects of the solution with this file.
    Solution(PathBuf),
}

impl PackagesSubject {
    /// Returns the file of the project or of the solution.
    pub(crate) fn file(&self) -> &Path {
        match self {
            Self::Project(file) | Self::Solution(file) => file,
        }
    }
}

/// The NuGet window of a project or of the solution, without its drawing: what it shows, and what it asks for that (specs/packages/nuget-window.md).
///
/// Whatever is asked goes to the [`PackageHost`] on behalf of whoever wants it, so nothing leaves the computer for an agent without Ask Package Sources. Each
/// request belongs to what it is for, and is cancelled when that is replaced; so an answer can never arrive for something else.
pub(crate) struct PackagesWindow {
    /// The identifier under which the document well keeps the tab.
    path: PathBuf,
    /// What it is about.
    subject: PackagesSubject,
    /// The host for packages.
    host: Entity<PackageHost>,
    /// The solution with the project.
    solution: Entity<SolutionService>,
    /// The person who has used the window, or else the agent that did last. What Rustide asks by itself later is asked on their behalf.
    origin: CommandOrigin,
    /// Whether something was not asked because an agent wanted it, so that it has to be asked again for a person.
    was_refused: bool,
    /// The page in view.
    page: PackagePage,
    /// The text in the search box.
    search_text: String,
    /// The texts that were searched for.
    earlier_searches: EarlierTexts,
    /// The source that is asked and whether versions before a release count, or `None` until it is read what was chosen before.
    choices: Option<RememberedPackageChoices>,
    /// The sources, once they are known.
    sources: Option<Arc<[PackageSource]>>,
    /// The results of Browse.
    search: Option<PackageSearch>,
    /// The task that waits for the end of typing.
    typing: Option<Task<()>>,
    /// The project as it was when the packages were listed.
    evaluated: Option<Arc<LoadedProject>>,
    /// The installed packages, or why they are not known.
    installed: Option<Result<Arc<InstalledPackages>, PackageTrouble>>,
    /// The request for them, while it is under way.
    listing: Option<Task<()>>,
    /// Whether the solution has changed since that request began, so that it is asked once more.
    is_listing_outdated: bool,
    /// The packages of each project, in the window of the solution.
    solution_listing: SolutionListing,
    /// The places of the projects that are checked in the table. It is never changed in place, so that another set is another one.
    checked_projects: Arc<BTreeSet<usize>>,
    /// Whether the buttons can change something, for the drawing.
    possible_changes: PossibleChanges,
    /// The version of the solution for which the packages were listed last.
    listed_version: u64,
    /// What is new about them, by their keys.
    news: HashMap<String, PackageNews>,
    /// The sources that are asked for that.
    news_sources: Vec<NewsSource>,
    /// The places of the installed packages with an update.
    updates: Vec<usize>,
    /// The keys of the updates that are checked.
    checked: BTreeSet<String>,
    /// The groups that are folded.
    folded: Vec<PackageGroup>,
    /// The rows of the page.
    rows: Vec<PackageRow>,
    /// The places of the rows in view.
    visible: Range<usize>,
    /// The pictures.
    pictures: PackagePictures,
    /// The selected package.
    selection: Option<PackageSelection>,
    /// What stands below its versions. It stays for the next package.
    details_page: DetailsPage,
    /// Whether the options below the versions are unfolded.
    is_options_open: bool,
    /// What the drawing keeps.
    drawing: PackagesDrawing,
    /// The change of packages that runs, or that has ended last.
    change: Option<Entity<PackageChangeRun>>,
    /// Whether it runs.
    is_changing: bool,
    /// The task that reads what was chosen before.
    _reading: Option<Task<()>>,
}

/// A source that is asked what is new about the installed packages, a hundred at a time (NUGET-051).
struct NewsSource {
    /// Its name.
    name: String,
    /// The places of the packages about which it was not asked yet.
    waiting: BTreeSet<usize>,
    /// The request under way.
    loading: Option<Task<()>>,
    /// Why it could not be asked. The rest is not tried then, because each try could take the longest time.
    trouble: Option<PackageTrouble>,
}

impl PackagesWindow {
    /// Creates the window of `subject`, whose tab has the identifier `path`, for whoever is behind this now. It opens on Installed (NUGET-002).
    pub(crate) fn new(
        path: PathBuf,
        subject: PackagesSubject,
        (host, solution): (&Entity<PackageHost>, &Entity<SolutionService>),
        origin: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) -> Self {
        context.observe(host, |this, _, host_context| this.follow_host(host_context)).detach();
        context.observe(solution, |this, _, solution_context| this.follow_project(solution_context)).detach();
        let choices = host.read(context).choices().cloned();
        let reading = choices.is_none().then(|| read_choices(context));
        let mut window = Self {
            path,
            subject,
            host: host.clone(),
            solution: solution.clone(),
            origin,
            was_refused: false,
            page: PackagePage::Installed,
            search_text: String::new(),
            earlier_searches: EarlierTexts::new(),
            choices,
            sources: None,
            search: None,
            typing: None,
            evaluated: None,
            installed: None,
            listing: None,
            is_listing_outdated: false,
            solution_listing: SolutionListing::default(),
            checked_projects: Arc::default(),
            possible_changes: PossibleChanges::default(),
            listed_version: 0,
            news: HashMap::new(),
            news_sources: Vec::new(),
            updates: Vec::new(),
            checked: BTreeSet::new(),
            folded: Vec::new(),
            rows: Vec::new(),
            visible: 0..0,
            pictures: PackagePictures::default(),
            selection: None,
            details_page: DetailsPage::Readme,
            is_options_open: false,
            drawing: PackagesDrawing::new(),
            change: None,
            is_changing: false,
            _reading: reading,
        };
        window.follow_host(context);
        window.list_installed(origin, context);
        window
    }

    /// Returns the identifier under which the document well keeps the tab.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what it is about.
    pub(crate) const fn subject(&self) -> &PackagesSubject {
        &self.subject
    }

    /// Returns whether it is about all projects of the solution.
    pub(crate) const fn is_solution(&self) -> bool {
        matches!(self.subject, PackagesSubject::Solution(_))
    }

    /// Returns the file of the project, if it is about one.
    pub(crate) fn project(&self) -> Option<&Path> {
        match &self.subject {
            PackagesSubject::Project(file) => Some(file),
            PackagesSubject::Solution(_) => None,
        }
    }

    /// Returns the name of the project, if it is about one.
    pub(crate) fn project_name(&self) -> Option<String> {
        self.project().map(|file| file.file_stem().unwrap_or_default().to_string_lossy().into_owned())
    }

    /// Returns the packages of the solution by projects, once they are known, if it is about the solution.
    pub(crate) fn solution_packages(&self) -> Option<&SolutionPackages> {
        self.shared_solution_packages().map(Arc::as_ref)
    }

    /// Returns what [`Self::solution_packages`] does, for whoever takes it to another thread.
    pub(crate) fn shared_solution_packages(&self) -> Option<&Arc<SolutionPackages>> {
        (self.is_solution() && matches!(self.installed, Some(Ok(_)))).then_some(&self.solution_listing.packages)
    }

    /// Returns the projects whose packages are not known, with the reasons, unless none is.
    pub(crate) fn project_troubles(&self) -> &[ProjectTrouble] {
        if self.solution_packages().is_some() { &self.solution_listing.troubles } else { &[] }
    }

    /// Returns the first project of the solution whose packages are not known, also when none are known at all.
    pub(crate) fn first_trouble(&self) -> Option<&ProjectTrouble> {
        self.solution_listing.troubles.first()
    }

    /// Returns the places of the projects that are checked in the table (NUGET-096).
    pub(crate) fn checked_projects(&self) -> &BTreeSet<usize> {
        &self.checked_projects
    }

    /// Returns what the buttons for the checked projects can do. The answer is kept from one frame to the next (NUGET-102).
    pub(crate) fn possible_changes(&self) -> ButtonAnswer {
        let selected = self.selection.as_ref().map(|selection| (selection.name.clone(), selection.chosen_version.clone()));
        let basis = ChangeBasis { packages: self.shared_solution_packages().cloned(), checked: Arc::clone(&self.checked_projects), selected };
        let can_change = |kind| solution_changes(self, kind, &CommandArguments::default()).is_ok();
        self.possible_changes.answer(basis, || ButtonAnswer { can_install: can_change(ChangeKind::Install), can_uninstall: can_change(ChangeKind::Uninstall) })
    }

    /// Returns the files of the projects that are checked in the table.
    pub(crate) fn checked_project_files(&self) -> impl Iterator<Item = &Path> {
        let projects = self.solution_packages().map_or_default(SolutionPackages::projects);
        self.checked_projects.iter().filter_map(|place| projects.get(*place)).map(|project| project.path.as_path())
    }

    /// Returns the host for packages.
    pub(crate) const fn host(&self) -> &Entity<PackageHost> {
        &self.host
    }

    /// Returns the page in view.
    pub(crate) const fn page(&self) -> PackagePage {
        self.page
    }

    /// Returns the text in the search box.
    pub(crate) fn search_text(&self) -> &str {
        &self.search_text
    }

    /// Returns the texts that were searched for, the latest first.
    pub(crate) fn earlier_searches(&self) -> &[String] {
        self.earlier_searches.texts()
    }

    /// Returns the results of Browse, if anything was asked.
    pub(crate) const fn search_results(&self) -> Option<&PackageSearch> {
        self.search.as_ref()
    }

    /// Returns the installed packages, or why they are not known.
    pub(crate) const fn installed(&self) -> Option<&Result<Arc<InstalledPackages>, PackageTrouble>> {
        self.installed.as_ref()
    }

    /// Returns what is new about the installed packages, by their keys.
    pub(crate) const fn news(&self) -> &HashMap<String, PackageNews> {
        &self.news
    }

    /// Returns the sources that could not be asked for news, with the reasons.
    pub(crate) fn news_troubles(&self) -> impl Iterator<Item = (&str, &PackageTrouble)> {
        self.news_sources.iter().filter_map(|source| Some((source.name.as_str(), source.trouble.as_ref()?)))
    }

    /// Returns how many packages have an update.
    pub(crate) const fn update_count(&self) -> usize {
        self.updates.len()
    }

    /// Returns the keys of the updates that are checked.
    pub(crate) const fn checked(&self) -> &BTreeSet<String> {
        &self.checked
    }

    /// Returns the rows of the page.
    pub(crate) fn rows(&self) -> &[PackageRow] {
        &self.rows
    }

    /// Returns whether `group` is unfolded.
    pub(crate) fn is_open(&self, group: PackageGroup) -> bool {
        !self.folded.contains(&group)
    }

    /// Returns the pictures.
    pub(crate) const fn pictures(&self) -> &PackagePictures {
        &self.pictures
    }

    /// Returns the selected package.
    pub(crate) const fn selection(&self) -> Option<&PackageSelection> {
        self.selection.as_ref()
    }

    /// Returns what stands below the versions.
    pub(crate) const fn details_page(&self) -> DetailsPage {
        self.details_page
    }

    /// Returns whether the options are unfolded.
    pub(crate) const fn is_options_open(&self) -> bool {
        self.is_options_open
    }

    /// Returns what the drawing keeps.
    pub(crate) const fn drawing(&self) -> &PackagesDrawing {
        &self.drawing
    }

    /// Returns what the drawing keeps, to change it.
    pub(crate) const fn drawing_mut(&mut self) -> &mut PackagesDrawing {
        &mut self.drawing
    }

    /// Returns on whose behalf Rustide asks by itself.
    pub(crate) const fn origin(&self) -> CommandOrigin {
        self.origin
    }

    /// Returns whether packages are being changed. Meanwhile the window is dimmed and takes no input (NUGET-030).
    pub(crate) const fn is_changing(&self) -> bool {
        self.is_changing
    }

    /// Returns the change of packages that runs, or that has ended last.
    pub(crate) const fn change(&self) -> Option<&Entity<PackageChangeRun>> {
        self.change.as_ref()
    }

    /// Returns the source that was chosen, or `None` for all of them. One that is gone or switched off counts as none.
    pub(crate) fn chosen_source(&self) -> Option<&str> {
        let chosen = self.choices.as_ref()?.source.as_deref()?;
        let sources = self.sources.as_ref()?;
        sources.iter().any(|source| source.is_enabled && source.name == chosen).then_some(chosen)
    }

    /// Returns whether versions before a release count.
    pub(crate) fn includes_prerelease(&self) -> bool {
        self.choices.as_ref().is_some_and(|choices| choices.should_include_prerelease)
    }

    /// Returns whether the list of the page is not complete yet (NUGET-008).
    pub(crate) fn is_loading_list(&self, app: &App) -> bool {
        let waits_for_sources = self.choices.is_none() || (self.sources.is_none() && !matches!(self.host.read(app).sources(), Some(Err(_))));
        let is_listing = self.installed.is_none() || self.listing.is_some();
        match self.page {
            PackagePage::Browse => waits_for_sources || self.typing.is_some() || self.search.as_ref().is_some_and(PackageSearch::is_loading),
            PackagePage::Installed | PackagePage::Consolidate => is_listing,
            PackagePage::Updates => is_listing || waits_for_sources || self.is_loading_news(),
        }
    }

    /// Returns whether a source has not said yet what is new.
    pub(crate) fn is_loading_news(&self) -> bool {
        self.news_sources.iter().any(|source| source.loading.is_some())
    }

    /// Returns the names of the sources that are asked now: the chosen one, or all that are switched on (NUGET-047).
    fn asked_sources(&self) -> Vec<String> {
        if let Some(chosen) = self.chosen_source() {
            return vec![chosen.to_owned()];
        }
        let sources = self.sources.as_deref().unwrap_or_default();
        sources.iter().filter(|source| source.is_enabled).map(|source| source.name.clone()).collect()
    }

    /// Notes that `origin` uses the window. What was not asked because an agent wanted it is asked again when a person goes on (NUGET-072).
    pub(crate) fn used_by(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.origin != CommandOrigin::User {
            self.origin = origin;
        }
        if origin == CommandOrigin::User && self.was_refused {
            self.was_refused = false;
            self.search = None;
            self.ask_everything(origin, context);
        }
    }

    /// Asks `question` on behalf of `origin`, reads the answer with `read` in the background and hands it to `take`. Dropping the task gives the question up.
    fn ask<Known: Send + 'static>(
        &self,
        (question, origin): (PackageQuestion, CommandOrigin),
        read: fn(&MessageFromHost) -> Result<Known, PackageTrouble>,
        take: impl FnOnce(&mut Self, Result<Known, PackageTrouble>, &mut Context<'_, Self>) + 'static,
        context: &mut Context<'_, Self>,
    ) -> Task<()> {
        let pending = self.host.update(context, |host, host_context| host.ask(question, origin, host_context));
        context.spawn(async move |window, task_context| {
            let answer = pending.wait().await;
            let known = task_context.background_executor().spawn(async move { answer.and_then(|message| read(&message)) }).await;
            let taken = window.update(task_context, |this, window_context| {
                this.was_refused |= known.as_ref().is_err_and(PackageTrouble::is_refusal);
                take(this, known, window_context);
                window_context.notify();
            });
            if taken.is_err() {
                tracing::debug!("a NuGet window was closed before its answer came");
            }
        })
    }

    /// Asks for everything that comes from the sources once more, on behalf of `origin`.
    fn ask_everything(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.ask_for_news(origin, context);
        self.start_search(origin, context);
        if let Some(selection) = &mut self.selection {
            selection.origin = origin;
        }
        self.load_selection(context);
        context.notify();
    }

    // What the window follows.

    /// Follows the sources: when others are known than before, they are asked.
    fn follow_host(&mut self, context: &mut Context<'_, Self>) {
        let known = match self.host.read(context).sources() {
            Some(Ok(sources)) => Some(Arc::clone(sources)),
            Some(Err(_)) | None => None,
        };
        // Sources that are not known for a while, such as after the host has stopped, do not make what is shown wrong.
        if let Some(sources) = known
            && self.sources.as_ref().is_none_or(|before| !Arc::ptr_eq(before, &sources))
        {
            self.sources = Some(sources);
            self.ask_everything(self.origin, context);
        }
        context.notify();
    }

    /// Takes what was chosen before for the solution (NUGET-007), unless something was chosen since.
    fn take_choices(&mut self, choices: RememberedPackageChoices, context: &mut Context<'_, Self>) {
        if self.choices.is_none() {
            self.choices = Some(self.host.update(context, |host, _| host.choices_or(choices)));
            self.arrange_updates();
            self.ask_everything(self.origin, context);
        }
    }

    /// Follows the project: when it was read again, as after a restore, its packages are listed again (NUGET-037, NUGET-070).
    fn follow_project(&mut self, context: &mut Context<'_, Self>) {
        let Some(project_file) = self.project() else {
            // Many changes come while the solution is opened; only what is another version is looked at, and that in the background.
            if self.solution.read(context).session().is_some_and(|session| session.version() != self.listed_version) {
                self.list_solution(CommandOrigin::Rustide, context);
            }
            return;
        };
        let state = self.solution.read(context).session().and_then(|session| session.project_state(project_file));
        let has_changed = match state.and_then(ProjectState::last_evaluated) {
            Some(project) => self.evaluated.as_ref().is_none_or(|before| !Arc::ptr_eq(before, project)),
            None => matches!(state, Some(ProjectState::Failed { .. })) && !matches!(self.installed, Some(Err(_))),
        };
        if has_changed {
            self.list_installed(CommandOrigin::Rustide, context);
            context.notify();
        }
    }

    /// Lists the installed packages because of `cause`: a person, an agent, or Rustide itself. What is shown stays until then. While the project is being read
    /// this waits, and [`Self::follow_project`] goes on.
    fn list_installed(&mut self, cause: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(project_file) = self.project().map(Path::to_path_buf) else {
            // Whoever asks wants every project as it is now.
            self.solution_listing = self.solution_listing.forgotten();
            self.listing = None;
            self.list_solution(cause, context);
            return;
        };
        let state = self.solution.read(context).session().and_then(|session| session.project_state(&project_file));
        let Some(project) = state.and_then(ProjectState::last_evaluated).cloned() else {
            if let Some(ProjectState::Failed { message }) = state {
                let trouble = PackageTrouble::Failed(PackageFailure::Failed { message: message.clone() });
                self.fail_installed(trouble);
            }
            return;
        };
        self.evaluated = Some(Arc::clone(&project));
        let Some(restore) = &project.restore else {
            self.take_installed(Arc::new(InstalledPackages::named(&project.package_references)), cause, context);
            return;
        };
        let question = PackageQuestion::Installed { project_path: project_file.to_string_lossy().into_owned(), restore_folder: restore.folder.clone() };
        let task = self.ask(
            (question, self.origin),
            read_installed,
            move |this, installed, window_context| match installed {
                Ok(installed) => {
                    let installed = installed.unwrap_or_else(|| InstalledPackages::named(&project.package_references));
                    this.take_installed(Arc::new(installed), cause, window_context);
                }
                Err(trouble) => this.fail_installed(trouble),
            },
            context,
        );
        self.listing = Some(task);
    }

    /// Lists the packages of the projects that have changed since the last time, because of `cause`. What is shown stays until then, and a list that is under
    /// way is finished first (NUGET-099).
    fn list_solution(&mut self, cause: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.listing.is_some() {
            self.is_listing_outdated = true;
            return;
        }
        let Some(session) = self.solution.read(context).session().cloned() else { return };
        self.listed_version = session.version();
        self.is_listing_outdated = false;
        let (before, host, origin) = (self.solution_listing.clone(), self.host.clone(), self.origin);
        self.listing = Some(context.spawn(async move |window, task_context| {
            let listed = before.renewed(session, &host, origin, task_context).await;
            if window.update(task_context, |this, window_context| this.take_solution(listed, cause, window_context)).is_err() {
                tracing::debug!("the NuGet window of the solution was closed before its packages were listed");
            }
        }));
    }

    /// Shows `listed`, or goes on waiting without it, because a project is still being read.
    fn take_solution(&mut self, listed: Option<SolutionListing>, cause: CommandOrigin, context: &mut Context<'_, Self>) {
        self.listing = None;
        if let Some(listed) = listed {
            let before = Arc::clone(&self.solution_listing.packages);
            let places = self.checked_projects.iter().filter_map(|place| listed.packages.place_of(&before.projects().get(*place)?.path));
            self.checked_projects = Arc::new(places.collect());
            self.solution_listing = listed;
            let first_trouble = self.solution_listing.troubles.first().map(|project| project.trouble.clone());
            match first_trouble.filter(|_| self.solution_listing.packages.projects().is_empty()) {
                Some(trouble) => self.fail_installed(trouble),
                None => self.take_installed(Arc::clone(self.solution_listing.packages.merged()), cause, context),
            }
        }
        if self.is_listing_outdated {
            self.list_solution(cause, context);
        }
        context.notify();
    }

    /// Shows that the installed packages are not known because of `trouble`.
    fn fail_installed(&mut self, trouble: PackageTrouble) {
        self.listing = None;
        self.installed = Some(Err(trouble));
        self.arrange_updates();
    }

    /// Shows `installed`, and asks what is new about it. When Rustide itself has listed the packages and they are only what the project file says, nothing is
    /// asked: an agent could have written names into it that would leave the computer on behalf of a person then (NUGET-043).
    fn take_installed(&mut self, installed: Arc<InstalledPackages>, cause: CommandOrigin, context: &mut Context<'_, Self>) {
        self.listing = None;
        let may_ask = cause != CommandOrigin::Rustide || installed.is_restored();
        self.news.clear();
        self.news_sources.clear();
        let has_other_details = self.follow_installed(&installed);
        self.installed = Some(Ok(installed));
        if has_other_details {
            self.load_details(context);
        }
        self.arrange_updates();
        if may_ask {
            self.ask_for_news(self.origin, context);
        }
        self.load_pictures(self.origin, context);
    }

    /// Takes over what `installed` says about the selected package. Returns whether that is another version to show: with a range, it is the one in use.
    fn follow_installed(&mut self, installed: &InstalledPackages) -> bool {
        let entry = self.selection.as_ref().and_then(|selection| installed.find(&selection.name));
        let range = entry.and_then(|entry| self.range_of(entry));
        let Some(selection) = &mut self.selection else { return false };
        selection.installed_version = entry.and_then(|entry| entry.package.version.clone());
        selection.range = range;
        if !selection.is_range_chosen {
            return false;
        }
        selection.is_range_chosen = selection.range.is_some();
        let in_use = entry.and_then(InstalledEntry::identity).map(|identity| identity.version);
        let has_changed = in_use.is_some() && selection.chosen_version != in_use;
        if has_changed {
            selection.chosen_version = in_use;
        }
        has_changed
    }

    /// Returns the range of versions that the project names for the package `entry`, if it names no single one (NUGET-022).
    pub(crate) fn range_of(&self, entry: &InstalledEntry) -> Option<String> {
        entry.range(self.evaluated.as_ref().map_or(&[], |project| project.package_references.as_slice()))
    }

    // What is new about the installed packages.

    /// Asks the sources what is new about the installed packages, on behalf of `origin`.
    fn ask_for_news(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.news.clear();
        self.news_sources.clear();
        self.arrange_updates();
        let (Some(Ok(installed)), Some(_)) = (&self.installed, &self.choices) else { return };
        let places = installed.entries().iter().enumerate();
        let waiting: BTreeSet<usize> = places.filter(|(_, entry)| entry.identity().is_some()).map(|(place, _)| place).collect();
        let names = self.asked_sources();
        self.news_sources = names.iter().map(|name| NewsSource { name: name.clone(), waiting: waiting.clone(), loading: None, trouble: None }).collect();
        for name in &names {
            self.ask_for_more_news(name, origin, context);
        }
    }

    /// Asks the source `name` about the next hundred packages: those in view first, then the top-level ones.
    fn ask_for_more_news(&mut self, name: &str, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(Ok(installed)) = &self.installed else { return };
        let installed = Arc::clone(installed);
        let in_view: Vec<usize> = self.visible_rows().filter_map(|row| if let PackageRow::Installed(place) = row { Some(place) } else { None }).collect();
        let Some(source) = self.news_sources.iter_mut().find(|source| source.name == name) else { return };
        let mut places: Vec<usize> = in_view.iter().copied().take(PackageMessageLimits::CHECKED_COUNT).filter(|place| source.waiting.remove(place)).collect();
        while places.len() < PackageMessageLimits::CHECKED_COUNT
            && let Some(place) = source.waiting.pop_first()
        {
            places.push(place);
        }
        let packages: Vec<PackageIdentity> = places.iter().filter_map(|place| installed.entries().get(*place)?.identity()).collect();
        if packages.is_empty() {
            return;
        }
        let asked = name.to_owned();
        let question = PackageQuestion::News { source: name.to_owned(), packages };
        let take = move |this: &mut Self, news, window_context: &mut Context<'_, Self>| this.take_news(&asked, news, origin, window_context);
        let task = self.ask((question, origin), read_news, take, context);
        if let Some(asked_source) = self.news_sources.iter_mut().find(|asked_source| asked_source.name == name) {
            asked_source.loading = Some(task);
        }
    }

    /// Takes what the source `name` has said about a hundred packages, and asks it about the next ones.
    fn take_news(&mut self, name: &str, news: Result<HashMap<String, PackageNews>, PackageTrouble>, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(source) = self.news_sources.iter_mut().find(|source| source.name == name) else { return };
        source.loading = None;
        match news {
            Ok(news) => {
                for (key, package_news) in news {
                    self.news.entry(key).or_default().merge(package_news);
                }
                self.arrange_updates();
                self.ask_for_more_news(name, origin, context);
            }
            Err(trouble) => source.trouble = Some(trouble),
        }
    }

    // The rows.

    /// Finds out which installed packages have an update, and makes the rows anew.
    fn arrange_updates(&mut self) {
        let should_include_prerelease = self.includes_prerelease();
        let entries = entries_of(self.installed.as_ref());
        let has_update = |entry: &InstalledEntry| InstalledPackages::update_of(entry, &self.news, should_include_prerelease).is_some();
        let updates: Vec<usize> = entries.iter().enumerate().filter(|(_, entry)| has_update(entry)).map(|(place, _)| place).collect();
        let keys: BTreeSet<&str> = updates.iter().filter_map(|place| entries.get(*place)).map(|entry| entry.key.as_str()).collect();
        self.checked.retain(|key| keys.contains(key.as_str()));
        self.updates = updates;
        self.arrange_rows();
    }

    /// Makes the rows of the page anew.
    fn arrange_rows(&mut self) {
        let entries = entries_of(self.installed.as_ref());
        let searched = self.search_text.trim().to_lowercase();
        let fits = |place: &usize| entries.get(*place).is_some_and(|entry| entry.key.contains(&searched));
        let rows = match self.page {
            PackagePage::Browse => (0..self.search.as_ref().map_or(0, |search| search.found().len())).map(PackageRow::Found).collect(),
            PackagePage::Updates => self.updates.iter().copied().filter(fits).map(PackageRow::Installed).collect(),
            PackagePage::Consolidate => self.divided().iter().copied().filter(fits).map(PackageRow::Installed).collect(),
            PackagePage::Installed => {
                let top_level_count = entries.iter().take_while(|entry| entry.is_top_level()).count();
                let groups = [(PackageGroup::TopLevel, 0..top_level_count), (PackageGroup::Transitive, top_level_count..entries.len())];
                let mut rows = Vec::new();
                for (group, places) in groups {
                    let fitting: Vec<usize> = places.filter(fits).collect();
                    if !fitting.is_empty() {
                        rows.push(PackageRow::Group(group, fitting.len()));
                        rows.extend(fitting.into_iter().filter(|_| self.is_open(group)).map(PackageRow::Installed));
                    }
                }
                rows
            }
        };
        self.rows = rows;
    }

    /// Returns the places of the packages that have different versions in use (NUGET-095).
    pub(crate) fn divided(&self) -> &[usize] {
        self.solution_packages().map_or(&[], SolutionPackages::divided)
    }

    /// Returns the rows in view.
    fn visible_rows(&self) -> impl Iterator<Item = PackageRow> + '_ {
        self.rows.iter().skip(self.visible.start).take(self.visible.len()).copied()
    }

    /// Takes `visible` as the rows in view, on behalf of `origin`: their pictures are loaded, and more results when the end of them is there (NUGET-011).
    pub(crate) fn show_rows(&mut self, visible: Range<usize>, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.visible = visible;
        self.load_pictures(origin, context);
        if self.page == PackagePage::Browse && self.visible.end >= self.rows.len() {
            self.load_next_parts(origin, context);
        }
        context.notify();
    }

    /// Loads the pictures of the rows in view on behalf of `origin`, and gives up those that are out of view (NUGET-052).
    fn load_pictures(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let wanted: Vec<WantedPicture> = self.visible_rows().filter_map(|row| self.picture_of(row)).collect();
        for picture in self.pictures.keep(&wanted) {
            let key = picture.key();
            let loaded = key.clone();
            let question = PackageQuestion::Picture { source: picture.source, package: picture.package };
            let task = self.ask(
                (question, origin),
                read_picture,
                move |this, read, _| {
                    let loaded_picture = read.unwrap_or_else(|trouble| {
                        tracing::debug!(%trouble, "a picture of a package could not be loaded");
                        None
                    });
                    this.pictures.take(loaded, loaded_picture);
                },
                context,
            );
            self.pictures.load(key, task);
        }
    }

    /// Returns the picture that `row` needs. That of an installed package is on this computer.
    fn picture_of(&self, row: PackageRow) -> Option<WantedPicture> {
        match row {
            PackageRow::Group(..) => None,
            PackageRow::Found(place) => {
                let found = self.search.as_ref()?.found().get(place)?;
                let package = PackageIdentity { name: found.package.name.clone(), version: found.package.version.clone() };
                Some(WantedPicture { package, source: Some(found.source.clone()) })
            }
            PackageRow::Installed(place) => Some(WantedPicture { package: entries_of(self.installed.as_ref()).get(place)?.identity()?, source: None }),
        }
    }

    // What the commands do. Each comes with whoever is behind it.

    /// Shows `page` (NUGET-003).
    ///
    /// # Errors
    ///
    /// Returns that only the window of the solution has the page.
    pub(crate) fn show_page(&mut self, page: PackagePage, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        if page == PackagePage::Consolidate && !self.is_solution() {
            return Err("Only the window of the solution has the page consolidate.".to_owned());
        }
        if self.page != page {
            self.page = page;
            self.selection = None;
            self.visible = 0..0;
            self.arrange_rows();
            self.load_pictures(origin, context);
        }
        self.start_search(origin, context);
        context.notify();
        Ok(())
    }

    /// Searches for `text` (NUGET-007): on Installed and Updates at once, on Browse when nothing was typed for a moment (NUGET-070).
    ///
    /// # Errors
    ///
    /// Returns that the text is too long.
    pub(crate) fn search(&mut self, text: &str, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        if text.chars().nth(PackageMessageLimits::SEARCH_LENGTH).is_some() {
            return Err(format!("A search text can have at most {} characters.", PackageMessageLimits::SEARCH_LENGTH));
        }
        if self.search_text == text {
            return Ok(());
        }
        text.clone_into(&mut self.search_text);
        self.search = None;
        self.arrange_rows();
        if self.page == PackagePage::Browse {
            self.typing = Some(context.spawn(async move |window, task_context| {
                task_context.background_executor().timer(TYPING_PAUSE).await;
                let started = window.update(task_context, |this, window_context| {
                    this.typing = None;
                    this.start_search(origin, window_context);
                });
                if started.is_err() {
                    tracing::debug!("a NuGet window was closed while something was typed in it");
                }
            }));
        }
        self.load_pictures(origin, context);
        context.notify();
        Ok(())
    }

    /// Starts the search of Browse on behalf of `origin`, unless its results are there or nobody sees them. What another search still asks is given up.
    fn start_search(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.page != PackagePage::Browse || self.typing.is_some() || self.sources.is_none() || self.choices.is_none() {
            return;
        }
        let text = self.search_text.trim().to_owned();
        let key = SearchKey { text, should_include_prerelease: self.includes_prerelease(), sources: self.asked_sources() };
        if self.search.as_ref().is_some_and(|search| *search.key() == key) {
            return;
        }
        if !key.text.is_empty() {
            self.earlier_searches = self.earlier_searches.with_latest(&key.text);
        }
        self.search = Some(PackageSearch::new(key));
        self.arrange_rows();
        self.load_next_parts(origin, context);
        context.notify();
    }

    /// Asks each source that may have more results for its next part, on behalf of `origin`.
    fn load_next_parts(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(search) = &self.search else { return };
        let key = search.key().clone();
        for (source, skipped_count) in search.next_parts() {
            let (text, should_include_prerelease) = (key.text.clone(), key.should_include_prerelease);
            let question = PackageQuestion::Search { source: source.clone(), text, should_include_prerelease, skipped_count };
            let asked = source.clone();
            let task = self.ask(
                (question, origin),
                read_found,
                move |this, part, window_context| {
                    if let Some(running) = &mut this.search {
                        running.take(&asked, part);
                    }
                    this.arrange_rows();
                    this.load_pictures(origin, window_context);
                },
                context,
            );
            if let Some(running) = &mut self.search {
                running.load(&source, task);
            }
        }
    }

    /// Loads more results of Browse (NUGET-011), on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns that there are none.
    pub(crate) fn load_more(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        let search = self.search.as_ref().filter(|_| self.page == PackagePage::Browse).ok_or("Only the page Browse loads its list in parts.")?;
        if !search.may_have_more() {
            return Err("The sources have no more results.".to_owned());
        }
        self.load_next_parts(origin, context);
        context.notify();
        Ok(())
    }

    /// Makes versions before a release count or not (NUGET-005), or changes that when `should_include` is `None`, on behalf of `origin`.
    pub(crate) fn include_prerelease(&mut self, should_include: Option<bool>, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let before = self.choices.clone().unwrap_or_default();
        let should_include_prerelease = should_include.unwrap_or(!before.should_include_prerelease);
        self.choose(RememberedPackageChoices { should_include_prerelease, ..before }, origin, context);
    }

    /// Chooses the source `name`, or all of them without a name (NUGET-005), on behalf of `origin`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such source, or that it is switched off.
    pub(crate) fn choose_source(&mut self, name: Option<&str>, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        let sources = self.sources.as_ref().ok_or("The package sources are not known yet.")?;
        let source = match name {
            None => None,
            Some(name) => {
                let found = sources.iter().find(|source| source.name.to_lowercase() == name.to_lowercase());
                let found = found.ok_or("The NuGet configuration has no source with this name.")?;
                if !found.is_enabled {
                    return Err("This source is switched off in the NuGet configuration.".to_owned());
                }
                Some(found.name.clone())
            }
        };
        let before = self.choices.clone().unwrap_or_default();
        self.choose(RememberedPackageChoices { source, ..before }, origin, context);
        Ok(())
    }

    /// Takes `choices`, remembers them for the solution and asks what depends on them.
    fn choose(&mut self, choices: RememberedPackageChoices, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.choices.as_ref() == Some(&choices) {
            return;
        }
        let has_other_source = self.choices.as_ref().is_none_or(|before| before.source != choices.source);
        self.host.update(context, |host, host_context| host.remember(choices.clone(), host_context));
        self.choices = Some(choices);
        self.arrange_updates();
        if has_other_source {
            self.ask_for_news(origin, context);
        }
        self.start_search(origin, context);
        if let Some(selection) = &mut self.selection {
            selection.origin = origin;
        }
        self.load_versions(context);
        context.notify();
    }

    /// Asks for everything once more (NUGET-005), on behalf of `origin`.
    pub(crate) fn refresh(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.host.update(context, PackageHost::refresh);
        self.pictures.clear();
        self.search = None;
        self.typing = None;
        self.arrange_rows();
        self.ask_everything(origin, context);
        self.list_installed(origin, context);
        self.load_pictures(origin, context);
        context.notify();
    }

    /// Shows `change`, which `origin` has begun, and loads everything again once it has ended (NUGET-031).
    pub(crate) fn follow_change(&mut self, change: Entity<PackageChangeRun>, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let following = context.observe(&change, move |this, observed, change_context| {
            if this.is_changing && observed.read(change_context).step().is_none() {
                this.is_changing = false;
                this.refresh(origin, change_context);
            }
            change_context.notify();
        });
        following.detach();
        self.is_changing = true;
        self.change = Some(change);
        context.notify();
    }

    /// Cancels the change that runs (NUGET-056).
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that it is being taken back already.
    pub(crate) fn cancel_change(&self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.change.clone().ok_or(NOT_CHANGING)?.update(context, PackageChangeRun::cancel)
    }

    /// Lets go of the change that runs, because the tab is closed: it is cancelled unless its file is written (NUGET-090).
    pub(crate) fn leave_change(&self, context: &mut Context<'_, Self>) {
        if let Some(change) = self.change.clone() {
            change.update(context, PackageChangeRun::leave);
        }
    }

    /// Folds or unfolds `group` (NUGET-012), on behalf of `origin`.
    pub(crate) fn toggle_group(&mut self, group: PackageGroup, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        if self.is_open(group) {
            self.folded.push(group);
        } else {
            self.folded.retain(|folded| *folded != group);
        }
        self.arrange_rows();
        self.load_pictures(origin, context);
        context.notify();
    }

    /// Folds or unfolds the options (NUGET-025).
    pub(crate) fn toggle_options(&mut self, context: &mut Context<'_, Self>) {
        self.is_options_open = !self.is_options_open;
        context.notify();
    }

    /// Checks the update of the package `name`, or takes its check away (NUGET-014).
    ///
    /// # Errors
    ///
    /// Returns that it has no update. An agent is told the same of one that only projects outside its folders have (NUGET-100).
    pub(crate) fn check_update(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = name.to_lowercase();
        if !self.update_keys().contains(&key) || !is_told_package(self, name, context) {
            return Err("There is no update for a package with this name.".to_owned());
        }
        if !self.checked.remove(&key) {
            self.checked.insert(key);
        }
        context.notify();
        Ok(())
    }

    /// Checks every update, or takes all checks away when each has one (NUGET-014).
    ///
    /// # Errors
    ///
    /// Returns that there is no update.
    pub(crate) fn check_all_updates(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let keys = self.update_keys();
        if keys.is_empty() {
            return Err("There are no updates.".to_owned());
        }
        self.checked = if self.checked == keys { BTreeSet::new() } else { keys };
        context.notify();
        Ok(())
    }

    /// Returns the keys of the packages with an update.
    fn update_keys(&self) -> BTreeSet<String> {
        let entries = entries_of(self.installed.as_ref());
        self.updates.iter().filter_map(|place| entries.get(*place)).map(|entry| entry.key.clone()).collect()
    }

    // The selected package.

    /// Selects the package `name` of the page, on behalf of `origin` (NUGET-006). On Installed it can be one that the search hides.
    ///
    /// # Errors
    ///
    /// Returns that the page has no such package. An agent is told the same of one that only projects outside its folders have (NUGET-100).
    pub(crate) fn select(&mut self, name: &str, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.page != PackagePage::Browse && !is_told_package(self, name, context) {
            return Err(NOT_LISTED.to_owned());
        }
        let installed = self.installed.as_ref().and_then(|installed| installed.as_ref().ok()).and_then(|installed| installed.find(name));
        let (listed_name, chosen_version, found_at) = match self.page {
            PackagePage::Browse => {
                let key = name.to_lowercase();
                let found = self.search.as_ref().and_then(|search| search.found().iter().find(|found| found.package.name.to_lowercase() == key));
                let found = found.ok_or(NOT_LISTED)?;
                (&found.package.name, Some(found.package.version.clone()), Some(found.source.clone()))
            }
            PackagePage::Installed => {
                let entry = installed.ok_or(NOT_LISTED)?;
                (&entry.package.name, entry.identity().map(|identity| identity.version), None)
            }
            PackagePage::Updates => {
                let entry = installed.ok_or(NOT_LISTED)?;
                let update = InstalledPackages::update_of(entry, &self.news, self.includes_prerelease()).ok_or(NOT_LISTED)?;
                (&entry.package.name, Some(update.to_owned()), None)
            }
            PackagePage::Consolidate => {
                let is_divided = |entry: &&InstalledEntry| self.divided().iter().any(|place| entries_of(self.installed.as_ref()).get(*place) == Some(*entry));
                let entry = installed.filter(is_divided).ok_or(NOT_LISTED)?;
                (&entry.package.name, entry.identity().map(|identity| identity.version), None)
            }
        };
        let mut selection = PackageSelection::new(listed_name.clone(), self.page, origin);
        selection.installed_version = installed.and_then(|entry| entry.package.version.clone());
        selection.chosen_version = chosen_version;
        selection.found_at = found_at;
        selection.range = installed.and_then(|entry| self.range_of(entry));
        selection.is_range_chosen = selection.range.is_some() && self.page == PackagePage::Installed;
        self.selection = Some(selection);
        self.checked_projects = Arc::new(self.first_checked_projects());
        self.load_selection(context);
        context.notify();
        Ok(())
    }

    /// Returns the projects that are checked when a package was just selected on the page (NUGET-096).
    fn first_checked_projects(&self) -> BTreeSet<usize> {
        let Some((packages, selection)) = self.solution_packages().zip(self.selection.as_ref()) else { return BTreeSet::new() };
        match self.page {
            PackagePage::Consolidate => packages.uses_of(&selection.name).iter().filter(|used| used.is_top_level).map(|used| used.project).collect(),
            PackagePage::Updates => lagging_uses(self, packages, &selection.name.to_lowercase()).map(|used| used.project).collect(),
            PackagePage::Browse | PackagePage::Installed => BTreeSet::new(),
        }
    }

    /// Checks the project at `path` in the table, or takes its check away (NUGET-096).
    ///
    /// # Errors
    ///
    /// Returns that there is no table, or that it has no such project, which is also what an agent is told of one that it may not use (NUGET-100).
    pub(crate) fn check_project(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), String> {
        let packages = self.project_table()?;
        let wanted = normalize_lexically(&self.subject.file().parent().unwrap_or(Path::new("")).join(path));
        let access = FileAccess::now(context);
        let place = packages.projects().iter().position(|project| is_same_path(&project.path, &wanted) && access.check(&project.path, None).is_ok());
        let place = place.ok_or("The table has no project with this file.")?;
        let mut checked = BTreeSet::clone(&self.checked_projects);
        if !checked.remove(&place) {
            checked.insert(place);
        }
        self.checked_projects = Arc::new(checked);
        context.notify();
        Ok(())
    }

    /// Checks every project in the table, or takes all checks away when each has one (NUGET-096).
    ///
    /// # Errors
    ///
    /// Returns that there is no table.
    pub(crate) fn check_all_projects(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let count = self.project_table()?.projects().len();
        self.checked_projects = Arc::new(if self.checked_projects.len() == count { BTreeSet::new() } else { (0..count).collect() });
        context.notify();
        Ok(())
    }

    /// Returns the packages of the projects when their table is shown.
    fn project_table(&self) -> Result<&SolutionPackages, String> {
        if !self.is_solution() {
            return Err("Only the window of the solution has a table of projects.".to_owned());
        }
        self.solution_packages().filter(|_| self.selection.is_some()).ok_or_else(|| NOTHING_SELECTED.to_owned())
    }

    /// Returns how the package `name` is written, when it is selected, installed or found by the search.
    pub(crate) fn listed_name(&self, name: &str) -> Option<&str> {
        let key = name.to_lowercase();
        let selected = self.selection.as_ref().map(|selection| selection.name.as_str()).filter(|selected| selected.to_lowercase() == key);
        let installed = || entries_of(self.installed.as_ref()).iter().find(|entry| entry.key == key).map(|entry| entry.package.name.as_str());
        let found = || self.search.iter().flat_map(PackageSearch::found).map(|found| found.package.name.as_str()).find(|found| found.to_lowercase() == key);
        selected.or_else(installed).or_else(found)
    }

    /// Chooses the version `version` of the selected package, or the range that the project names, on behalf of `origin` (NUGET-022).
    ///
    /// # Errors
    ///
    /// Returns that nothing is selected, or that this is neither a plain version nor that range.
    pub(crate) fn choose_version(&mut self, version: &str, origin: CommandOrigin, context: &mut Context<'_, Self>) -> Result<(), String> {
        let selection = self.selection.as_mut().ok_or(NOTHING_SELECTED)?;
        let is_range = selection.range.as_deref() == Some(version);
        if !is_range {
            check_version(version)?;
        }
        selection.origin = origin;
        selection.is_range_chosen = is_range;
        // Before the first restore of a range no version is in use, and the details stay those of the version before.
        let shown = if is_range { selection.installed_version.clone().filter(|installed| check_version(installed).is_ok()) } else { Some(version.to_owned()) };
        if shown.is_some() {
            selection.chosen_version = shown;
        }
        self.load_details(context);
        context.notify();
        Ok(())
    }

    /// Shows `page` below the versions, on behalf of `origin`. It stays for the next package (NUGET-026).
    pub(crate) fn show_details_page(&mut self, page: DetailsPage, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        self.details_page = page;
        self.load_words(origin, context);
        context.notify();
    }

    /// Loads everything about the selected package.
    fn load_selection(&mut self, context: &mut Context<'_, Self>) {
        self.load_versions(context);
        self.load_details(context);
    }

    /// Asks each source for the versions of the selected package.
    fn load_versions(&mut self, context: &mut Context<'_, Self>) {
        let (sources, should_include_prerelease) = (self.asked_sources(), self.includes_prerelease());
        let Some(selection) = &mut self.selection else { return };
        selection.versions.clear();
        selection.left_out_version_count = 0;
        selection.versions_trouble = None;
        selection.version_requests.clear();
        let (name, origin) = (selection.name.clone(), selection.origin);
        for source in sources {
            let asked = source.clone();
            let question = PackageQuestion::Versions { source: source.clone(), name: name.clone(), should_include_prerelease };
            let task = self.ask(
                (question, origin),
                read_versions,
                move |this, versions, window_context| {
                    let Some(selected) = &mut this.selection else { return };
                    selected.take_versions(&asked, versions);
                    if selected.chosen_version.is_none() && selected.version_requests.is_empty() {
                        selected.chosen_version = selected.latest_stable_version().or_else(|| selected.latest_prerelease_version()).map(str::to_owned);
                        this.load_details(window_context);
                    }
                },
                context,
            );
            if let Some(selected) = &mut self.selection {
                selected.version_requests.push((source, task));
            }
        }
    }

    /// Asks for the details of the chosen version: on this computer, if it is the installed one, and then one source after the other until one has them.
    fn load_details(&mut self, context: &mut Context<'_, Self>) {
        let sources = self.asked_sources();
        let Some(selection) = &mut self.selection else { return };
        selection.forget_details();
        let Some(version) = &selection.chosen_version else { return };
        let mut places = VecDeque::new();
        if selection.installed_version.as_ref() == Some(version) {
            places.push_back(None);
        }
        let (first, others): (Vec<_>, Vec<_>) = sources.into_iter().partition(|source| selection.found_at.as_ref() == Some(source));
        places.extend(first.into_iter().chain(others).map(Some));
        self.describe(places, PackageTrouble::NotFound, context);
    }

    /// Asks the first of `places` for the details, and the others when it has none. In the end it was `trouble`.
    fn describe(&mut self, mut places: VecDeque<Option<String>>, trouble: PackageTrouble, context: &mut Context<'_, Self>) {
        let Some(selection) = &mut self.selection else { return };
        let Some((version, place)) = selection.chosen_version.clone().zip(places.pop_front()) else {
            selection.details = Loaded::Failed(trouble);
            return;
        };
        let package = PackageIdentity { name: selection.name.clone(), version };
        let (origin, source) = (selection.origin, place.clone());
        let task = self.ask(
            (PackageQuestion::Details { source, package }, origin),
            read_details,
            move |this, details, window_context| match details {
                Ok(details) => {
                    if let Some(selected) = &mut this.selection {
                        selected.details = Loaded::Known(details);
                        selected.place = place;
                    }
                    this.load_words(origin, window_context);
                }
                Err(PackageTrouble::NotFound) => this.describe(places, trouble, window_context),
                Err(found) => this.describe(places, found, window_context),
            },
            context,
        );
        if let Some(selected) = &mut self.selection {
            selected.details = Loaded::Loading(task);
        }
    }

    /// Asks for the text of the page in view on behalf of `origin`, from where the details came, once those are known.
    fn load_words(&mut self, origin: CommandOrigin, context: &mut Context<'_, Self>) {
        let page = self.details_page;
        let text = match page {
            DetailsPage::Readme => PackageText::Readme,
            DetailsPage::License => PackageText::License,
            DetailsPage::Details => return,
        };
        let Some(selection) = &mut self.selection else { return };
        let is_needed = matches!(selection.words(page), Some(Loaded::NotAsked | Loaded::Failed(_)));
        let Some(package) = selection.details.known().filter(|_| is_needed).map(|details| details.package.clone()) else { return };
        if page == DetailsPage::License && !selection.has_license_text() {
            selection.set_words(page, Loaded::Known(None));
            return;
        }
        let question = PackageQuestion::Text { source: selection.place.clone(), package, text };
        let task = self.ask(
            (question, origin),
            read_words,
            move |this, words, _| {
                if let Some(selected) = &mut this.selection {
                    selected.set_words(page, words.map_or_else(Loaded::Failed, Loaded::Known));
                }
            },
            context,
        );
        if let Some(selected) = &mut self.selection {
            selected.set_words(page, Loaded::Loading(task));
        }
    }
}

/// Checks that `version` is one plain version.
///
/// # Errors
///
/// Returns that it is none, or too long to be one, as a sentence.
pub(crate) fn check_version(version: &str) -> Result<(), String> {
    if version.chars().nth(PackageMessageLimits::NAME_LENGTH).is_some() || PackageVersionNumber::parse(version).is_none() {
        return Err("This is not one plain version, such as 1.2.3 or 2.0.0-beta.1.".to_owned());
    }
    Ok(())
}

/// Returns the packages of `installed`, or none while they are not known.
fn entries_of(installed: Option<&Result<Arc<InstalledPackages>, PackageTrouble>>) -> &[InstalledEntry] {
    installed.and_then(|known| known.as_ref().ok()).map_or(&[], |known| known.entries())
}

/// Returns the task that reads what was chosen before in the NuGet windows of the open solution, and hands it to the window.
fn read_choices(context: &Context<'_, PackagesWindow>) -> Task<()> {
    let folder = SolutionState::folder(context);
    context.spawn(async move |window, task_context| {
        let read = async move { folder.and_then(|folder| RememberedPackageChoices::read(&folder)).unwrap_or_default() };
        let choices = task_context.background_executor().spawn(read).await;
        if window.update(task_context, |this, window_context| this.take_choices(choices, window_context)).is_err() {
            tracing::debug!("a NuGet window was closed at once");
        }
    })
}
