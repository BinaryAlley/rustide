//! The [`BreakpointService`] type.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    mem,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription, Task};
use rustide_debug_adapter::SourceFile;
use rustide_platform::PathDestination;
use rustide_workspace::{
    Breakpoint, BreakpointBinding, BreakpointGroups, BreakpointId, BreakpointSettings, BreakpointSettingsError, DocumentEdit, EditLog, KeptBreakpoints,
    LineBreakpoint, SourcePosition, add_label, has_label, would_wait_for_itself,
};

use crate::{
    DebugService, DocumentEdits, DocumentEditsEvent, ExitWork, FileAccess, ListedBreakpoint, RegistrationError, RenamedFiles, SolutionService, StatusMessage,
    breakpoint_list::{BreakpointList, BreakpointMovement},
    breakpoint_store::BreakpointStore,
    register_exit_work,
    unsaved_breakpoints::{LeftBreakpoints, as_in_documents, as_in_files, have_unsaved_edits},
};

/// The longest time that an exiting Rustide waits for the file of the breakpoints.
const WRITING_PATIENCE: Duration = Duration::from_secs(5);

/// How long it takes until breakpoints are read again that could not be read.
const READING_INTERVAL: Duration = Duration::from_secs(3);

/// What the status bar says about them.
const NOT_READ_MESSAGE: &str = "The breakpoints of the solution could not be read. Those that you set now are added to them as soon as they can be.";

/// The application's breakpoint service.
struct MainBreakpoints(Entity<BreakpointService>);

impl Global for MainBreakpoints {}

/// The breakpoints of the user, whether or not a window shows them and whether or not a program is debugged (specs/debugger/breakpoints.md).
///
/// This is the one place that knows them. The margin of the editor, the Breakpoints window, the settings of a breakpoint and the commands all read them here
/// and change them here. Its contract:
///
/// # What it offers
///
/// - [`BreakpointService::all`] and [`BreakpointService::in_file`] return the breakpoints by file and by place in it. There is at most one at the start of a
///   statement. A [`BreakpointId`] names one for as long as Rustide runs, also when its text moves. A path is compared as the operating system does it.
/// - [`BreakpointService::set`], [`BreakpointService::remove`] and [`BreakpointService::set_enabled`] change them at once, before, during and after a debugging
///   session. Several are changed in one call, so that the debugger and the file are told once.
/// - [`BreakpointService::groups`] returns the groups, which [`BreakpointService::add_group`], [`BreakpointService::set_group`] and
///   [`BreakpointService::remove_groups`] change, [`BreakpointService::change_labels`] changes labels, and [`BreakpointService::import`] adds many.
/// - [`BreakpointService::set_settings`] gives breakpoints other conditions, another message and the rest of [`BreakpointSettings`] (BREAKPOINT-080).
/// - [`BreakpointService::binding`] returns what the debugger says of one, and [`BreakpointService::hit_count`] how often it was hit in this session.
///
/// # What a feature may rely on
///
/// - Whoever shows breakpoints observes the entity. It notifies after every change of anything that it offers, once for all that happened together, and not
///   when nothing changed. So an edit of a text without breakpoints costs the observers nothing.
/// - Whoever does something for the breakpoints of each file, as the marks in the documents do, subscribes to [`ChangedBreakpoints`] instead, which names the
///   file when only what is in one file has changed. So an edit of one document costs nothing for the others (BREAKPOINT-070).
/// - Breakpoints follow every edit of an open document by themselves, and go back when the document is closed without saving (BREAKPOINT-018). They follow a
///   file that is renamed in Rustide.
/// - They belong to the open solution: they come with it and go with it, and the service keeps them in the user's own file (BREAKPOINT-017). While they are
///   read, the list is empty, and what the user sets meanwhile stays. When they cannot be read, the status bar says so once, the file stays as it is, and they
///   are read again until they can be.
/// - Nothing waits: the debugger and the disk answer later, and the observers are told then (AGENTS.md rule 24).
///
/// # What a feature must do
///
/// - Give a statement that the program can pause at. The service does not read the source file.
/// - Ask [`BreakpointService::may_use`] before it changes or tells a breakpoint for whoever is behind it, who can be an agent. The other functions do not know
///   on whose behalf they are called (BREAKPOINT-055).
/// - Change nothing while the service or [`DebugService`] is being updated.
///
/// # Adding to what a breakpoint can do
///
/// What the user says of a breakpoint is a field of [`Breakpoint`], which the file keeps beside the others, with a function here that changes it. What decides
/// whether the program pauses at it, or what happens there, is a field of [`BreakpointSettings`]. The debugging session gets the settings with the line and
/// decides by itself, since the user is to see nothing of a pause that does not count (BREAKPOINT-082). This service only shows what the session has counted,
/// and switches off what is to be switched off once hit.
#[derive(Debug)]
pub struct BreakpointService {
    /// The breakpoints, by file and place.
    breakpoints: BreakpointList,
    /// The groups that they can be in.
    groups: BreakpointGroups,
    /// The number of the last breakpoint.
    last_number: u64,
    /// The solution whose breakpoints they are.
    solution_path: Option<PathBuf>,
    /// Keeps them over a restart, when there is a folder for the user's files.
    store: Option<BreakpointStore>,
    /// Whether a breakpoint has moved since they were written.
    has_moved: bool,
    /// The breakpoints of closed solutions whose documents have edits that are not saved.
    left: Vec<LeftBreakpoints>,
    /// The edits that are not in a file yet, and those since the session began.
    edits: EditLog,
    /// What is known of the debugging session, while there is one.
    session: Option<SessionPlaces>,
    /// Reads the breakpoints of the solution, until they are known.
    reading: Option<Task<()>>,
    /// Whether the solution is still loading, whose messages in the status bar would take the place of others.
    is_loading: bool,
    /// Whether the status bar has yet to say that they could not be read.
    has_untold_failure: bool,
    /// Where the paths of the files with breakpoints lead, as far as that is known.
    destinations: HashMap<PathBuf, PathDestination>,
    /// Finds out where the others lead.
    following: Option<Task<()>>,
    /// The subscriptions to the solution and the debugging session.
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ChangedBreakpoints> for BreakpointService {}

/// Which breakpoints have changed, or what is known of them. How often one was hit is not among it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangedBreakpoints {
    /// Those in the file at this path, whose breakpoints can have it written in another way.
    InFile(PathBuf),
    /// Any of them.
    All,
}

/// The breakpoints as the debugged program has them, whose text stays as it was when the session began (BREAKPOINT-018).
#[derive(Debug, Default)]
struct SessionPlaces {
    /// The number of the first edit since the session began.
    first_edit: u64,
    /// The line that each breakpoint has in the program.
    lines: HashMap<BreakpointId, u32>,
    /// The breakpoints of each file that the session was told.
    told: BTreeMap<PathBuf, Vec<LineBreakpoint>>,
    /// How often each breakpoint was hit that was hit at all.
    hit_counts: HashMap<BreakpointId, u64>,
    /// What the debuggers had said last of each file when the observers were told, as [`DebugService::breakpoint_changes`] numbers it.
    changes: BTreeMap<String, Vec<(u64, u64)>>,
}

impl BreakpointService {
    /// Creates the service of `app`, which follows `solution` and keeps the breakpoints of each solution in `folder`, or only in memory without one.
    ///
    /// # Errors
    ///
    /// Returns the error of [`register_exit_work`] when this was called before.
    pub fn register(app: &mut App, solution: &Entity<SolutionService>, folder: Option<PathBuf>) -> Result<Entity<Self>, RegistrationError> {
        let debug = DebugService::global(app);
        let store = folder.map(|folder| BreakpointStore::new(folder, app));
        let service = app.new(|context| {
            let subscriptions = vec![
                context.observe(solution, |this: &mut Self, observed, observer_context| {
                    let known = observed.read(observer_context);
                    let path = known.session().map(|session| session.solution().path().to_path_buf());
                    this.is_loading = known.is_loading();
                    this.follow_solution(path, observer_context);
                    this.tell_failure(observer_context);
                }),
                context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context)),
            ];
            Self {
                breakpoints: BreakpointList::default(),
                groups: BreakpointGroups::default(),
                last_number: 0,
                solution_path: None,
                store,
                has_moved: false,
                left: Vec::new(),
                edits: EditLog::default(),
                session: None,
                reading: None,
                is_loading: false,
                has_untold_failure: false,
                destinations: HashMap::new(),
                following: None,
                _subscriptions: subscriptions,
            }
        });
        let finished = service.clone();
        let finish = Rc::new(move |finish_app: &mut App| finished.update(finish_app, |this, context| this.finish(context)));
        register_exit_work(app, ExitWork { name: "Breakpoints", limit: WRITING_PATIENCE, finish })?;
        let edited = service.clone();
        DocumentEdits::follow(app, Rc::new(move |event, follower_app| edited.update(follower_app, |this, context| this.follow_edits(event, context))));
        let renamed = service.clone();
        RenamedFiles::follow(app, move |old, new, follower_app| renamed.update(follower_app, |this, context| this.follow_rename(old, new, context)));
        app.set_global(MainBreakpoints(service.clone()));
        Ok(service)
    }

    /// Returns the service of `app`, or `None` when nothing has registered it.
    pub fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainBreakpoints>().map(|main| main.0.clone())
    }

    /// Returns every breakpoint, by file and by place in it.
    pub fn all(&self) -> &[ListedBreakpoint] {
        self.breakpoints.all()
    }

    /// Returns the groups, also those that no breakpoint is in.
    pub const fn groups(&self) -> &BreakpointGroups {
        &self.groups
    }

    /// Returns the breakpoints in the file at `path`, by place.
    pub fn in_file(&self, path: &Path) -> impl Iterator<Item = &ListedBreakpoint> {
        self.breakpoints.in_file(path)
    }

    /// Returns the breakpoint `id`, or `None` when it is gone.
    pub fn get(&self, id: BreakpointId) -> Option<&ListedBreakpoint> {
        self.breakpoints.get(id)
    }

    /// Returns whether the one with `access` may be told of `listed` and may change it. Where a path leads is only known a moment after its first breakpoint is
    /// in the list. Until then an agent may not use it, since the path can go through a link.
    pub fn may_use(&self, listed: &ListedBreakpoint, access: &FileAccess) -> bool {
        let path = &listed.breakpoint.path;
        access.is_unrestricted() || self.destinations.get(path).is_some_and(|known| access.check(path, Some(known)).is_ok())
    }

    /// Returns what the debugger says of the breakpoint `id`; `None` without a session, and for one that is disabled, which the debugger is not told.
    pub fn binding(&self, id: BreakpointId, app: &App) -> Option<BreakpointBinding> {
        self.binding_of(self.get(id)?, app)
    }

    /// Returns what [`BreakpointService::binding`] does for `listed`, without looking for it. Whoever tells of many uses this.
    pub fn binding_of(&self, listed: &ListedBreakpoint, app: &App) -> Option<BreakpointBinding> {
        let line = self.session.as_ref()?.lines.get(&listed.id)?;
        if !listed.breakpoint.is_enabled {
            return None;
        }
        DebugService::breakpoint_binding(app, &listed.breakpoint.path, *line)
    }

    /// Returns how often the breakpoint `id` was hit in this session, which is never without one (BREAKPOINT-081).
    pub fn hit_count(&self, id: BreakpointId) -> u64 {
        self.session.as_ref().and_then(|session| session.hit_counts.get(&id)).copied().unwrap_or_default()
    }

    /// Sets a breakpoint at `statement` of the file at `path`, which is absolute and written plainly, and returns it. When there is one that begins there, that
    /// one stays as it is.
    pub fn set(&mut self, path: &Path, statement: Range<SourcePosition>, context: &mut Context<'_, Self>) -> BreakpointId {
        if let Some(there) = self.in_file(path).find(|listed| listed.breakpoint.statement.start == statement.start) {
            return there.id;
        }
        // Every way to write the path of a file means the same file, so all its breakpoints have the first one.
        let known = self.in_file(path).next().map_or_else(|| path.to_path_buf(), |listed| listed.breakpoint.path.clone());
        let listed = self.numbered(Breakpoint::new(known, statement));
        let id = listed.id;
        self.breakpoints.add(vec![listed]);
        self.finish_change(context);
        id
    }

    /// Removes the breakpoints `ids`, as far as they are there.
    pub fn remove(&mut self, ids: &[BreakpointId], context: &mut Context<'_, Self>) {
        if self.breakpoints.remove(&ids.iter().copied().collect()) {
            self.finish_change(context);
        }
    }

    /// Switches the breakpoints `ids` on or off, as far as they are there.
    pub fn set_enabled(&mut self, ids: &[BreakpointId], is_enabled: bool, context: &mut Context<'_, Self>) {
        self.change_each(ids, |breakpoint| breakpoint.is_enabled = is_enabled, context);
    }

    /// Gives the breakpoints `ids`, as far as they are there, the labels `added`, and takes the labels `removed` from them. Their others stay (BREAKPOINT-069).
    pub fn change_labels(&mut self, ids: &[BreakpointId], added: &[String], removed: &[String], context: &mut Context<'_, Self>) {
        let change = |breakpoint: &mut Breakpoint| {
            breakpoint.labels.retain(|label| !has_label(removed, label));
            for label in added {
                add_label(&mut breakpoint.labels, label);
            }
        };
        self.change_each(ids, change, context);
    }

    /// Makes sure that there is a group `name`, and returns how it is written, or `None` when no group can be called that.
    pub fn add_group(&mut self, name: &str, context: &mut Context<'_, Self>) -> Option<String> {
        let count = self.groups.count();
        let written = self.groups.add(name)?;
        if self.groups.count() != count {
            self.finish_change(context);
        }
        Some(written)
    }

    /// Puts the breakpoints `ids`, as far as they are there, into the group `group`, which has to exist, or into none.
    pub fn set_group(&mut self, ids: &[BreakpointId], group: Option<&str>, context: &mut Context<'_, Self>) {
        let written = group.and_then(|name| self.groups.find(name)).map(str::to_owned);
        if group.is_some() == written.is_some() {
            self.change_each(ids, |breakpoint| breakpoint.group.clone_from(&written), context);
        }
    }

    /// Removes the groups `names`, as far as they are there. The breakpoints in them stay, outside of any group (BREAKPOINT-065).
    pub fn remove_groups(&mut self, names: &[String], context: &mut Context<'_, Self>) {
        let mut gone = HashSet::new();
        for name in names {
            let written = self.groups.find(name).map(str::to_owned);
            self.groups.remove(name);
            gone.extend(written);
        }
        if gone.is_empty() {
            return;
        }
        for listed in self.breakpoints.iter_mut() {
            if listed.breakpoint.group.as_ref().is_some_and(|group| gone.contains(group)) {
                listed.breakpoint.group = None;
            }
        }
        self.finish_change(context);
    }

    /// Returns the breakpoints `ids`, as far as they are there, with the groups that they are in, for a file of their own (BREAKPOINT-071).
    pub fn kept(&self, ids: &[BreakpointId]) -> KeptBreakpoints {
        let wanted: HashSet<BreakpointId> = ids.iter().copied().collect();
        let listed: Vec<&ListedBreakpoint> = self.all().iter().filter(|listed| wanted.contains(&listed.id)).collect();
        let mut kept = Self::as_kept(&listed);
        for group in listed.iter().filter_map(|one| one.breakpoint.group.as_ref()) {
            kept.groups.add(group);
        }
        kept
    }

    /// Adds the breakpoints of `kept` to what there is, with the groups of those that are new, and returns how many are. Where there is one already, that one
    /// stays as it is (BREAKPOINT-072).
    pub fn import(&mut self, kept: KeptBreakpoints, context: &mut Context<'_, Self>) -> usize {
        // A group by itself is not added: whether it can be seen afterwards would tell an agent that there was one of that name.
        let added = self.add_all(KeptBreakpoints { groups: BreakpointGroups::default(), ..kept });
        if added > 0 {
            self.finish_change(context);
        }
        added
    }

    /// Gives each breakpoint of `changes` its settings, as far as it is there. One that waits for a breakpoint that is not there waits for none.
    ///
    /// # Errors
    ///
    /// Returns [`BreakpointSettingsError::WaitsForItself`] when a breakpoint would wait for itself, also through others. Nothing changes then.
    pub fn set_settings(&mut self, changes: Vec<(BreakpointId, BreakpointSettings)>, context: &mut Context<'_, Self>) -> Result<(), BreakpointSettingsError> {
        let mut waits: HashMap<BreakpointId, BreakpointId> =
            self.all().iter().filter_map(|listed| Some((listed.id, listed.breakpoint.settings.waits_for?))).collect();
        for (id, settings) in &changes {
            waits.remove(id);
            waits.extend(settings.waits_for.map(|awaited| (*id, awaited)));
        }
        if waits.iter().any(|(id, awaited)| would_wait_for_itself(*id, *awaited, |waiting| waits.get(&waiting).copied())) {
            return Err(BreakpointSettingsError::WaitsForItself);
        }
        let mut has_changed = false;
        let mut wanted: HashMap<BreakpointId, BreakpointSettings> = changes.into_iter().collect();
        for listed in self.breakpoints.iter_mut() {
            if let Some(settings) = wanted.remove(&listed.id).filter(|settings| listed.breakpoint.settings != *settings) {
                listed.breakpoint.settings = settings;
                has_changed = true;
            }
        }
        if has_changed {
            self.finish_change(context);
        }
        Ok(())
    }

    /// Takes that a debugging session begins with the texts as they are now, and returns the breakpoints of each source file that are on, with their lines.
    pub(crate) fn begin_session(app: &mut App) -> Vec<(SourceFile, Vec<LineBreakpoint>)> {
        let Some(service) = Self::main(app) else { return Vec::new() };
        service.update(app, |this, _| {
            this.session = Some(SessionPlaces { first_edit: this.edits.next_number(), ..SessionPlaces::default() });
            this.changed_lines()
        })
    }

    /// Returns the breakpoints of each source file as the session was told them, for one more program that joins it (DEBUGRUN-157).
    pub(crate) fn told_breakpoints(app: &App) -> Vec<(SourceFile, Vec<LineBreakpoint>)> {
        let service = Self::main(app).map(|service| service.read(app));
        let told = service.and_then(|this| this.session.as_ref()).map(|session| &session.told);
        told.into_iter().flatten().filter(|(_, breakpoints)| !breakpoints.is_empty()).map(|(path, lines)| (source_file(path), lines.clone())).collect()
    }

    /// Returns the source file at `path` and the line that `place` in its text has in the program of the session, which can be older than the text
    /// (BREAKPOINT-018, DEBUGRUN-120). Without a session it is the line in the text.
    pub(crate) fn place_in_program(app: &App, path: &Path, place: SourcePosition) -> (SourceFile, u32) {
        let service = Self::main(app).map(|service| service.read(app));
        let line = service.and_then(|this| this.session.as_ref().map(|session| line_before(&this.edits, path, place, session.first_edit)));
        (source_file(path), line.unwrap_or(place.line))
    }
}

impl BreakpointService {
    /// Returns `breakpoint` with an identifier of its own. It is not in the list yet.
    const fn numbered(&mut self, breakpoint: Breakpoint) -> ListedBreakpoint {
        self.last_number = self.last_number.saturating_add(1);
        ListedBreakpoint { id: BreakpointId::new(self.last_number), breakpoint }
    }

    /// Adds those of `kept` that begin where none does yet, with the groups that they are in, and its groups. Returns how many breakpoints that were.
    fn add_all(&mut self, kept: KeptBreakpoints) -> usize {
        let known: Vec<&ListedBreakpoint> = self.breakpoints.all().iter().collect();
        let mut ids: Vec<BreakpointId> = known.iter().map(|one| one.id).collect();
        let mut all = KeptBreakpoints { groups: mem::take(&mut self.groups), ..Self::as_kept(&known) };
        let added = all.add(kept);
        self.groups = all.groups;
        let mut new: Vec<ListedBreakpoint> = all.breakpoints.into_iter().skip(ids.len()).map(|breakpoint| self.numbered(breakpoint)).collect();
        ids.extend(new.iter().map(|listed| listed.id));
        let places: HashMap<BreakpointId, BreakpointId> = (1_u64..).map(BreakpointId::new).zip(ids).collect();
        for listed in &mut new {
            listed.breakpoint.settings.waits_for = listed.breakpoint.settings.waits_for.and_then(|place| places.get(&place).copied());
        }
        self.breakpoints.add(new);
        added
    }

    /// Returns those of `listed` as a file keeps them, where one that waits names the other by its place among them, counted from one. One that waits for a
    /// breakpoint that is not among them waits for none.
    fn as_kept(listed: &[&ListedBreakpoint]) -> KeptBreakpoints {
        let places: HashMap<BreakpointId, BreakpointId> = listed.iter().map(|one| one.id).zip((1_u64..).map(BreakpointId::new)).collect();
        let kept = |one: &&ListedBreakpoint| {
            let mut breakpoint = one.breakpoint.clone();
            breakpoint.settings.waits_for = breakpoint.settings.waits_for.and_then(|awaited| places.get(&awaited).copied());
            breakpoint
        };
        KeptBreakpoints { breakpoints: listed.iter().map(kept).collect(), groups: BreakpointGroups::default() }
    }

    /// Lets `change` change the breakpoints `ids`, as far as they are there, and tells of it when one is another one then.
    fn change_each(&mut self, ids: &[BreakpointId], change: impl Fn(&mut Breakpoint), context: &mut Context<'_, Self>) {
        if ids.is_empty() {
            return;
        }
        let wanted: HashSet<BreakpointId> = ids.iter().copied().collect();
        let mut has_changed = false;
        for listed in self.breakpoints.iter_mut().filter(|listed| wanted.contains(&listed.id)) {
            let before = listed.breakpoint.clone();
            change(&mut listed.breakpoint);
            has_changed |= listed.breakpoint != before;
        }
        if has_changed {
            self.finish_change(context);
        }
    }

    /// Finds out in the background where the paths lead that are new in the list.
    fn follow_paths(&mut self, context: &mut Context<'_, Self>) {
        let wanted: HashSet<&Path> = self.breakpoints.files().collect();
        self.destinations.retain(|path, _| wanted.contains(path.as_path()));
        let unknown: Vec<PathBuf> = wanted.into_iter().filter(|path| !self.destinations.contains_key(*path)).map(Path::to_path_buf).collect();
        if unknown.is_empty() {
            return;
        }
        let finding = context.background_spawn(async move {
            let follow = |path: PathBuf| {
                let destination = PathDestination::of(&path);
                (path, destination)
            };
            unknown.into_iter().map(follow).collect::<Vec<_>>()
        });
        self.following = Some(context.spawn(async move |service, task_context| {
            let found = finding.await;
            if service.update(task_context, |this, _| this.destinations.extend(found)).is_err() {
                tracing::debug!("the paths of the breakpoints were followed after Rustide had let go of them");
            }
        }));
    }

    /// Keeps what the user has changed, and tells the debugger and the observers.
    fn finish_change(&mut self, context: &mut Context<'_, Self>) {
        self.free_waiting();
        self.follow_paths(context);
        self.write();
        self.tell_debugger(context);
        Self::tell(ChangedBreakpoints::All, context);
    }

    /// Tells the observers that something has changed, and the subscribers what.
    fn tell(changed: ChangedBreakpoints, context: &mut Context<'_, Self>) {
        context.emit(changed);
        context.notify();
    }

    /// Lets the breakpoints that wait for one that is gone wait no longer (BREAKPOINT-086).
    fn free_waiting(&mut self) {
        let there: HashSet<BreakpointId> = self.all().iter().map(|listed| listed.id).collect();
        for listed in self.breakpoints.iter_mut() {
            listed.breakpoint.settings.waits_for = listed.breakpoint.settings.waits_for.filter(|awaited| there.contains(awaited));
        }
    }

    /// Writes the breakpoints of the open solution. Without one they are not kept.
    fn write(&mut self) {
        self.has_moved = false;
        // Until the kept ones are there, writing would lose them. What was set meanwhile is written with them.
        if self.reading.is_none()
            && let (Some(store), Some(solution_path)) = (&self.store, &self.solution_path)
        {
            store.write(solution_path.clone(), Self::to_keep(self.all(), &self.groups));
        }
    }

    /// Returns all of `breakpoints` and `groups` as the file keeps them.
    fn to_keep(breakpoints: &[ListedBreakpoint], groups: &BreakpointGroups) -> KeptBreakpoints {
        // In the order in which they were set, which the numbers have again when they are read.
        let mut listed: Vec<&ListedBreakpoint> = breakpoints.iter().collect();
        listed.sort_unstable_by_key(|one| one.id);
        KeptBreakpoints { groups: groups.clone(), ..Self::as_kept(&listed) }
    }

    /// Keeps where the breakpoints stand in the files on the disk, because the solution is about to close or Rustide to end, and what is not saved can be
    /// thrown away. While the kept breakpoints are not known, what was set is added to them.
    fn keep_at_end(&self) {
        let (Some(store), Some(solution_path)) = (&self.store, &self.solution_path) else { return };
        let kept = || Self::to_keep(as_in_files(&self.breakpoints, &self.edits).all(), &self.groups);
        if self.reading.is_some() {
            if !(self.breakpoints.is_empty() && self.groups.is_empty()) {
                store.add(solution_path.clone(), kept());
            }
        } else if self.has_moved || have_unsaved_edits(&self.breakpoints, &self.edits) {
            store.write(solution_path.clone(), kept());
        }
    }

    /// Takes the breakpoints of the open solution away once they are kept. They go on following their text while a document with some of them is not saved.
    fn leave_solution(&mut self) {
        self.keep_at_end();
        let (breakpoints, groups) = (mem::take(&mut self.breakpoints), mem::take(&mut self.groups));
        let is_known = self.store.is_some() && self.reading.take().is_none();
        if let Some(solution_path) = self.solution_path.take()
            && is_known
            && have_unsaved_edits(&breakpoints, &self.edits)
        {
            self.left.push(LeftBreakpoints { solution_path, breakpoints, groups });
        }
    }

    /// Moves the breakpoints of closed solutions in the file at `path` as `edits` do.
    fn move_left(&mut self, path: &Path, edits: &[DocumentEdit]) {
        for left in &mut self.left {
            left.breakpoints.follow_edits(path, edits);
        }
    }

    /// Writes the breakpoints of the closed solutions that have some in the file at `path`, which was just saved.
    fn write_left(&self, path: &Path) {
        let Some(store) = &self.store else { return };
        for left in self.left.iter().filter(|left| left.breakpoints.in_file(path).next().is_some()) {
            store.write(left.solution_path.clone(), Self::to_keep(as_in_files(&left.breakpoints, &self.edits).all(), &left.groups));
        }
    }

    /// Forgets the closed solutions whose breakpoints are kept where they stand.
    fn forget_left(&mut self) {
        let edits = &self.edits;
        self.left.retain(|left| have_unsaved_edits(&left.breakpoints, edits));
    }

    /// Keeps what is not kept yet, because Rustide ends, and returns what ends when the file has everything. The service does it when Rustide ends. A feature
    /// that still changes breakpoints then, with work of its own ([`ExitWork`]), does it again behind that.
    pub fn finish(&self, context: &Context<'_, Self>) -> Task<Result<(), String>> {
        self.keep_at_end();
        let written = self.store.as_ref().map(BreakpointStore::finish);
        context.background_spawn(async move {
            match written {
                Some(done) => done.await.map_err(|_| "the breakpoints were not written".to_owned()),
                None => Ok(()),
            }
        })
    }

    /// Writes them when edits have moved one since.
    fn write_if_moved(&mut self) {
        if self.has_moved {
            self.write();
        }
    }

    /// Takes that the open solution is the one at `path`, or none. The breakpoints of the one before go, and those of the new one are read.
    fn follow_solution(&mut self, path: Option<PathBuf>, context: &mut Context<'_, Self>) {
        if self.solution_path == path {
            return;
        }
        if self.solution_path.is_some() {
            self.leave_solution();
        }
        self.has_untold_failure = false;
        self.has_moved = false;
        self.solution_path = path;
        if let Some(index) = self.left.iter().position(|left| Some(&left.solution_path) == self.solution_path.as_ref()) {
            // They are known better than from the file, which has them where they were saved.
            let LeftBreakpoints { breakpoints, groups, .. } = self.left.remove(index);
            self.reading = None;
            self.take_kept(Self::to_keep(breakpoints.all(), &groups), context);
            return;
        }
        self.reading = self.store.clone().zip(self.solution_path.clone()).map(|(store, solution_path)| Self::read(store, solution_path, context));
        self.tell_debugger(context);
        Self::tell(ChangedBreakpoints::All, context);
    }

    /// Reads what `store` has for the solution at `solution_path`, again and again until that is known.
    fn read(store: BreakpointStore, solution_path: PathBuf, context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |service, task_context| {
            let mut has_failed = false;
            // Without an answer Rustide is ending.
            while let Ok(read) = store.read(solution_path.clone()).await {
                let taken = service.update(task_context, |this, update_context| match read {
                    Ok(kept) => {
                        this.take_kept(this.in_documents(kept), update_context);
                        true
                    }
                    Err(error) => {
                        if !has_failed {
                            tracing::warn!(%error, "the breakpoints of the solution are not known");
                            this.has_untold_failure = true;
                            this.tell_failure(update_context);
                        }
                        false
                    }
                });
                if taken.unwrap_or(true) {
                    break;
                }
                has_failed = true;
                task_context.background_executor().timer(READING_INTERVAL).await;
            }
        })
    }

    /// Says in the status bar that the breakpoints could not be read, if that is to be said, as soon as the solution has loaded.
    fn tell_failure(&mut self, context: &mut Context<'_, Self>) {
        if self.has_untold_failure && !self.is_loading {
            self.has_untold_failure = false;
            StatusMessage::set(context, NOT_READ_MESSAGE);
        }
    }

    /// Returns `kept`, which the file has where the statements stand on the disk, where they stand in the open documents.
    fn in_documents(&self, kept: KeptBreakpoints) -> KeptBreakpoints {
        // What waits for another one names it by its place, so the places are the identifiers here.
        let places = (1_u64..).map(BreakpointId::new);
        let listed: Vec<ListedBreakpoint> = places.zip(kept.breakpoints).map(|(id, breakpoint)| ListedBreakpoint { id, breakpoint }).collect();
        Self::to_keep(as_in_documents(&BreakpointList::new(listed), &self.edits).all(), &kept.groups)
    }

    /// Takes `kept`, what is known of the open solution, beside what was set before that was known.
    fn take_kept(&mut self, kept: KeptBreakpoints, context: &mut Context<'_, Self>) {
        self.reading = None;
        let has_new = !self.breakpoints.is_empty() || !self.groups.is_empty();
        self.add_all(kept);
        if has_new {
            self.write();
        }
        // With the next save the file gets them where they stand now.
        self.has_moved |= have_unsaved_edits(&self.breakpoints, &self.edits);
        self.follow_paths(context);
        self.tell_debugger(context);
        Self::tell(ChangedBreakpoints::All, context);
    }

    /// Follows what happened to the text of a document (BREAKPOINT-018).
    fn follow_edits(&mut self, event: DocumentEditsEvent<'_>, context: &mut Context<'_, Self>) {
        match event {
            DocumentEditsEvent::Edited { path, edit, .. } => {
                self.edits.record(path, slice::from_ref(edit));
                self.move_left(path, slice::from_ref(edit));
                self.move_in(path, slice::from_ref(edit), context);
            }
            DocumentEditsEvent::Saved { path, unsaved_count } => {
                self.edits.mark_saved(path, unsaved_count);
                self.write_left(path);
                self.forget_left();
                if self.session.is_none() {
                    self.edits.forget_saved_in(path, self.edits.next_number());
                }
                self.write_if_moved();
            }
            DocumentEditsEvent::Discarded { path } => {
                let before = self.edits.next_number();
                self.edits.take_back_unsaved(path);
                let steps: Vec<DocumentEdit> = self.edits.steps(path, before..self.edits.next_number()).collect();
                self.move_left(path, &steps);
                self.forget_left();
                self.move_in(path, &steps, context);
                if self.session.is_none() {
                    self.edits.forget_saved_in(path, self.edits.next_number());
                }
                self.write_if_moved();
            }
        }
    }

    /// Moves the breakpoints in the file at `path` as `edits` do, one after the other. Two that come together at one place become one. This runs with every key
    /// that is typed, so it looks at the breakpoints of that file alone unless one is gone (BREAKPOINT-070).
    fn move_in(&mut self, path: &Path, edits: &[DocumentEdit], context: &mut Context<'_, Self>) {
        let changed = match self.breakpoints.follow_edits(path, edits) {
            BreakpointMovement::Nothing => return,
            BreakpointMovement::Moved => ChangedBreakpoints::InFile(path.to_path_buf()),
            BreakpointMovement::SomeGone => {
                // One that is gone is gone for those that wait for it, in any file, and for the debugger. The others keep their lines there.
                self.free_waiting();
                self.tell_debugger(context);
                ChangedBreakpoints::All
            }
        };
        self.has_moved = true;
        Self::tell(changed, context);
    }

    /// Takes that the file or folder at `old` is called `new` now.
    fn follow_rename(&mut self, old: &Path, new: &Path, context: &mut Context<'_, Self>) {
        // The document can be open with unsaved edits, which the breakpoints follow back when it is closed without saving.
        self.edits.follow_rename(old, new);
        if self.breakpoints.rename(old, new) {
            self.write();
            self.follow_paths(context);
            Self::tell(ChangedBreakpoints::All, context);
        }
    }

    /// Takes that the document of the file at `old` was saved to the file at `new`, and is that one's now: its breakpoints go with it, in place of those of the
    /// file that was replaced (FILECMD-049).
    pub(crate) fn move_to_file(&mut self, old: &Path, new: &Path, context: &mut Context<'_, Self>) {
        let replaced = self.in_file(new).map(|listed| listed.id).collect();
        let has_replaced = self.breakpoints.remove(&replaced);
        if self.breakpoints.rename(old, new) || has_replaced {
            self.finish_change(context);
        }
    }

    /// Follows the debugging session: takes over how often each breakpoint was hit, switches off those that are to be switched off once hit, and forgets the
    /// session when it has ended. This runs with everything that happens in the session, so it tells only what is new (BREAKPOINT-070).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let Some(known) = &mut self.session else { return };
        if !DebugService::can_stop(context) {
            self.session = None;
            self.edits.forget_saved();
            Self::tell(ChangedBreakpoints::All, context);
            return;
        }
        let debug = DebugService::global(context);
        // There is no program for a moment while it is started again. Nothing is known of the breakpoints then.
        let session = debug.read(context);
        let hit_counts = session.breakpoint_hits();
        let numbers = session.breakpoint_changes();
        let is_on = |id: &BreakpointId| self.breakpoints.get(*id).is_some_and(|listed| listed.breakpoint.is_enabled);
        let spent: Vec<BreakpointId> = session.spent_breakpoints().into_iter().filter(is_on).collect();
        let is_changed = |path: &&String| known.changes.get(*path) != numbers.get(*path);
        let changed: BTreeSet<PathBuf> = known.changes.keys().chain(numbers.keys()).filter(is_changed).map(PathBuf::from).collect();
        let has_news = known.hit_counts != hit_counts || !changed.is_empty();
        known.hit_counts = hit_counts;
        known.changes = numbers;
        self.set_enabled(&spent, false, context);
        for path in changed {
            context.emit(ChangedBreakpoints::InFile(path));
        }
        if has_news {
            context.notify();
        }
    }

    /// Tells the session the files whose breakpoints have changed since it was told them.
    fn tell_debugger(&mut self, context: &mut Context<'_, Self>) {
        let changed = self.changed_lines();
        if changed.is_empty() {
            return;
        }
        DebugService::global(context).update(context, |debug, debug_context| {
            for (source, breakpoints) in changed {
                debug.set_breakpoints(&source, &breakpoints, debug_context);
            }
        });
    }

    /// Returns the breakpoints that are on of each file of which the session was told other ones, with their lines in the debugged program, and takes that it
    /// is told them now. Without a session there are none.
    fn changed_lines(&mut self) -> Vec<(SourceFile, Vec<LineBreakpoint>)> {
        let Some(session) = &mut self.session else { return Vec::new() };
        let edits = &self.edits;
        let mut wanted: BTreeMap<PathBuf, Vec<LineBreakpoint>> = session.told.keys().map(|path| (path.clone(), Vec::new())).collect();
        for ListedBreakpoint { id, breakpoint } in self.breakpoints.all() {
            let first_edit = session.first_edit;
            let line = *session.lines.entry(*id).or_insert_with(|| line_before(edits, &breakpoint.path, breakpoint.statement.start, first_edit));
            if breakpoint.is_enabled {
                wanted.entry(breakpoint.path.clone()).or_default().push(LineBreakpoint { id: *id, line, settings: breakpoint.settings.clone() });
            }
        }
        let mut changed = Vec::new();
        for (path, mut breakpoints) in wanted {
            breakpoints.sort_by_key(|breakpoint| breakpoint.line);
            if session.told.get(&path).is_some_and(|told| *told == breakpoints) {
                continue;
            }
            changed.push((source_file(&path), breakpoints.clone()));
            session.told.insert(path, breakpoints);
        }
        changed
    }
}

/// Returns the file at `path` as the debugger is told it.
fn source_file(path: &Path) -> SourceFile {
    let name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
    SourceFile { name, path: path.to_string_lossy().into_owned() }
}

/// Returns the line that `place` in the file at `path` had before the edits with the number `first_edit` and later ones, by going back through them.
fn line_before(edits: &EditLog, path: &Path, place: SourcePosition, first_edit: u64) -> u32 {
    let steps: Vec<DocumentEdit> = edits.steps(path, first_edit..edits.next_number()).collect();
    steps.iter().rev().fold(place, |earlier, edit| edit.opposite().map(earlier)).line
}
