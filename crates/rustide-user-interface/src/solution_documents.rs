//! The [`SolutionDocuments`] type.

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Subscription, Task, WeakEntity};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_platform::PathDestination;
use rustide_workspace::{
    FilePresence, RememberedDocument, RememberedDocumentGroup, RememberedDocumentGroups, RememberedDocuments, RememberedTab, RememberedTabs,
    SolutionStateFolder, TabWords,
};

use crate::{
    CommandDispatcher, DocumentFocus, DocumentWell, ExitWork, FileAccess, ModalDialog, ReadingTurns, Setting, SettingsRegistry, SolutionService, SolutionState,
    SplitAxis, StatusMessage, TextField, ToolWindowId,
    document_memory::{DocumentMemory, OpenWork},
    document_well::OpenTab,
    found_files::{FoundDocument, find_files},
    lost_documents::LostDocuments,
    register_exit_work,
    returning_document::ReturningDocument,
    returning_tabs::bring_tab_back,
    text_field_in_use::TextFieldInUse,
    tool_window_in_use::ToolWindowInUse,
};

/// Whether the documents that were open with a solution are opened again with it (SOLSTATE-050, OPTPROJ-001).
pub const REOPEN_DOCUMENTS: Setting<bool> = Setting {
    name: "documents.reopen-with-solution",
    default: true,
    description: "Whether opening a solution also opens the documents that were open when it was closed. They are remembered either way.",
};

/// How long a change waits before it is written, so that several are written together (SOLSTATE-024).
const WRITING_DELAY: Duration = Duration::from_secs(5);

/// How long Rustide waits for the file when it exits (EXITING-011).
const WRITING_PATIENCE: Duration = Duration::from_secs(2);

/// Remembers which documents are open with a solution, and opens them again with it (specs/shell/solution-folder-state.md, SOLSTATE-020 to SOLSTATE-034).
///
/// Only a Rustide with a window does that: the application calls [`Self::start`] once. An editor takes part with [`crate::DocumentView::place`],
/// [`crate::DocumentView::put_place`], [`crate::DocumentView::is_not_showable`] and [`ReadingTurns`]. A feature with tabs that are no files takes part with
/// [`crate::ReturningTab`].
#[derive(Debug)]
pub struct SolutionDocuments {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// What reads and writes the file.
    memory: DocumentMemory,
    /// How far it is with the open solution.
    phase: Phase,
    /// How things were when the last solution was closed, or when this started.
    before: BeforeOpening,
    /// The arrangement of the documents that was written or waits for that.
    seen_arrangement: u64,
    /// Writes the last changes after a while.
    writing: Option<Task<()>>,
    /// The documents that came back.
    brought_back: HashSet<PathBuf>,
    /// The documents whose file cannot be read at the moment, each with the one before it (SOLSTATE-023).
    unreachable: Vec<(Option<PathBuf>, RememberedDocument)>,
    /// What there is to say about documents that did not come back.
    report: ReturnReport,
    /// Follow the documents and the solution.
    _subscriptions: [Subscription; 2],
}

/// The service of the application.
struct MainSolutionDocuments(Entity<SolutionDocuments>);

impl Global for MainSolutionDocuments {}

/// How far the service is with the open solution.
#[derive(Debug)]
enum Phase {
    /// There is no solution, or nothing can be remembered about it.
    Closed,
    /// The documents are about to come back. What is remembered stays as it is until then (SOLSTATE-031). Dropping the task gives up.
    Returning {
        /// Finds the documents.
        _task: Task<()>,
    },
    /// What is open is remembered in this folder.
    Remembering(SolutionStateFolder),
    /// What is remembered stays as it is, because an agent opened the solution (SOLSTATE-031).
    LeftAlone,
}

/// How things were before a solution was opened, which tells what the user did since.
#[derive(Debug, Default)]
struct BeforeOpening {
    /// How often a document had become the active one.
    uses: u64,
    /// Where the user worked, or `None` while there was no window to work in.
    workplace: Option<Workplace>,
}

/// Where the user works, besides the active document.
#[derive(Debug, PartialEq, Eq)]
struct Workplace {
    /// The tool window.
    tool_window: Option<ToolWindowId>,
    /// The text field.
    text_field: Option<Entity<TextField>>,
}

/// What the status bar says about documents that did not come back, once all others were read (SOLSTATE-023).
#[derive(Debug, Default)]
struct ReturnReport {
    /// Those whose file is gone or cannot be shown any more.
    lost: LostDocuments,
    /// The documents that are still being read, with what follows them.
    unread: HashMap<PathBuf, Subscription>,
}

impl Workplace {
    /// Returns where the user works now, or `None` without a window.
    fn current(app: &App) -> Option<Self> {
        ModalDialog::main_window(app)?;
        Some(Self { tool_window: ToolWindowInUse::current(app), text_field: TextFieldInUse::current(app) })
    }
}

impl SolutionDocuments {
    /// Begins to remember the open documents of `documents` with the solution that is open in `solution`. When Rustide exits, it waits for the last write.
    pub fn start(app: &mut App, solution: &Entity<SolutionService>, documents: &Entity<DocumentWell>) {
        let service = app.new(|context| {
            let subscriptions = [
                context.observe(documents, |this: &mut Self, _, documents_context| this.documents_changed(documents_context)),
                context.observe(solution, |this, _, solution_context| this.tell(solution_context)),
            ];
            Self {
                documents: documents.clone(),
                solution: solution.clone(),
                memory: DocumentMemory::new(context),
                phase: Phase::Closed,
                before: BeforeOpening::default(),
                seen_arrangement: 0,
                writing: None,
                brought_back: HashSet::new(),
                unreachable: Vec::new(),
                report: ReturnReport::default(),
                _subscriptions: subscriptions,
            }
        });
        let finishing = service.clone();
        let finish = Rc::new(move |finish_app: &mut App| finishing.update(finish_app, Self::finish));
        if let Err(error) = register_exit_work(app, ExitWork { name: "Open documents", limit: WRITING_PATIENCE, finish }) {
            tracing::error!(%error, "Rustide does not wait for the open documents to be remembered when it exits");
        }
        app.set_global(MainSolutionDocuments(service));
    }

    /// Takes in that the solution was read which [`SolutionState::folder`] belongs to now, and which `opener` has opened.
    pub(crate) fn solution_opened(app: &mut App, opener: CommandOrigin) {
        if let Some(service) = Self::main(app) {
            service.update(app, |this, context| this.begin_return(opener, context));
        }
    }

    /// Takes in that the open solution, if any, is closed, before anything else is about the next one.
    pub(crate) fn solution_closes(app: &mut App) {
        if let Some(service) = Self::main(app) {
            service.update(app, |this, context| this.close(context));
        }
    }

    /// Returns the service of `app`, if one was started.
    fn main(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainSolutionDocuments>().map(|main| main.0.clone())
    }

    /// Begins to bring back the documents of the solution that was just read and that `opener` has opened: those that `opener` may use at this moment
    /// (SOLSTATE-027).
    fn begin_return(&mut self, opener: CommandOrigin, context: &mut Context<'_, Self>) {
        let Some(folder) = SolutionState::folder(context) else { return };
        let read = self.memory.read(folder.clone(), FileAccess::of(context, opener));
        // Until then the setting has its default.
        let settings = SettingsRegistry::loaded(context);
        let returning = context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            settings.await;
            let remembered = read.await.unwrap_or_default();
            let (finding, tabs, groups) = task_context.update(|app| {
                let wanted = if SettingsRegistry::get(app, &REOPEN_DOCUMENTS) { remembered } else { OpenWork::default() };
                (find_files(wanted.documents.documents, &folder, app), wanted.tabs.tabs, wanted.groups)
            });
            let found = finding.await;
            let next = if matches!(opener, CommandOrigin::Agent(_)) { Phase::LeftAlone } else { Phase::Remembering(folder) };
            if service.update(task_context, |this, return_context| this.bring_back((found, tabs, groups), opener, next, return_context)).is_err() {
                tracing::debug!("documents were to come back after their service was gone");
            }
        });
        self.phase = Phase::Returning { _task: returning };
    }

    /// Opens those of the documents `found` whose file is there on behalf of `opener`, with `tabs` between them, all in their `groups`, and goes on in the
    /// phase `next`.
    fn bring_back(
        &mut self,
        (found, tabs, groups): (Vec<FoundDocument>, Vec<RememberedTab>, RememberedDocumentGroups),
        opener: CommandOrigin,
        next: Phase,
        context: &mut Context<'_, Self>,
    ) {
        self.phase = next;
        let tabs = behind_documents(tabs, &found);
        // An agent whose connection has ended meanwhile has fewer folders now.
        let access = FileAccess::of(context, opener);
        let mut present = Vec::new();
        // Where the files lead that no editor shows any more.
        let mut destinations = HashMap::new();
        let mut before = None;
        for FoundDocument { document, presence, destination } in found.into_iter().filter(|found| access.check(&found.document.path, None).is_ok()) {
            let path = document.path.clone();
            match presence {
                FilePresence::Present => {
                    destinations.extend(destination.map(|followed| (path.clone(), followed)));
                    present.push(document);
                }
                FilePresence::Gone => {
                    self.report.lost.add_gone(path, destination);
                    continue;
                }
                FilePresence::Unreachable => self.unreachable.push((before, document)),
            }
            before = Some(path);
        }
        if !present.is_empty() || !tabs.is_empty() {
            self.open((present, destinations), (tabs, groups), opener, context);
        }
        // What the user opened, closed or moved until now is remembered too.
        self.documents_changed(context);
        self.tell(context);
    }

    /// Opens the documents `present` beside those that are open already, and `tabs`, each behind the document with it. `destinations` says where those lead
    /// that no editor shows any more, which decides whether an agent is told of them (SOLSTATE-023). `groups` says in which group each stands (SOLSTATE-037).
    fn open(
        &mut self,
        (present, mut destinations): (Vec<RememberedDocument>, HashMap<PathBuf, PathDestination>),
        (tabs, groups): (Vec<PlacedTab>, RememberedDocumentGroups),
        opener: CommandOrigin,
        context: &mut Context<'_, Self>,
    ) {
        let documents = self.documents.clone();
        // Whoever opened the solution opens them, whoever runs a command at the moment. What Rustide does by itself it does for the person.
        let on_behalf_of = if matches!(opener, CommandOrigin::Agent(_)) { opener } else { CommandOrigin::User };
        let (mut returning, without_editor) = CommandDispatcher::run_for(context, on_behalf_of, |app| {
            ReadingTurns::line_up(app, |open_app| ReturningDocument::open_all(present, &documents, open_app))
        });
        let (group_of_document, group_of_tab) = places_in(&groups);
        for document in &mut returning {
            document.group = group_of_document.get(document.path.as_path()).copied().unwrap_or_default();
        }
        self.brought_back = returning.iter().map(|document| document.path.clone()).collect();
        for path in without_editor {
            let destination = destinations.remove(&path);
            self.report.lost.add_not_showable(path, destination);
        }
        for document in &returning {
            let Some(entry) = document.entry.as_ref().filter(|entry| entry.is_loading(context)) else { continue };
            let (service, path) = (context.weak_entity(), document.path.clone());
            let read = Rc::new(move |read_app: &mut App| {
                if service.update(read_app, |this, read_context| this.document_changed(&path, read_context)).is_err() {
                    tracing::debug!("a document that came back was read after its service was gone");
                }
            });
            self.report.unread.insert(document.path.clone(), entry.observe(context, read));
        }
        // The first tab behind a document goes there last, so that it is the first.
        for (before, tab) in tabs.into_iter().rev() {
            let group = group_of_tab.get(&tab.index).copied().unwrap_or_default();
            let Some(brought) = bring_tab_back(tab, &documents, context).map(|brought| ReturningDocument { group, ..brought }) else { continue };
            if returning.iter().any(|document| document.path == brought.path) {
                // Somebody else has written the file, because no two tabs show the same.
                continue;
            }
            let index = before.and_then(|path| returning.iter().position(|document| document.path == path)).map_or(0, |index| index + 1);
            returning.insert(index, brought);
        }
        // The user goes first: what they opened or went to meanwhile stays (SOLSTATE-026).
        let is_document_chosen = documents.read(context).uses() != self.before.uses;
        let has_gone_elsewhere = self.before.workplace.is_some() && Workplace::current(context) != self.before.workplace;
        let focus = if has_gone_elsewhere { DocumentFocus::Stays } else { DocumentFocus::Moves };
        documents.update(context, |well, well_context| well.bring_back(returning, &groups, (!is_document_chosen).then_some(focus), well_context));
    }

    /// Follows the document at `path`, which came back and was being read: one that cannot be shown is closed, and so is one that turned out to lead where the
    /// agent that opened the solution may not read, of which nothing is said.
    fn document_changed(&mut self, path: &Path, context: &mut Context<'_, Self>) {
        let entry = self.documents.read(context).find(path).cloned();
        if entry.as_ref().is_some_and(|entry| entry.is_loading(context)) || self.report.unread.remove(path).is_none() {
            return;
        }
        if let Some(lost) = entry.filter(|entry| entry.is_not_showable(context) || entry.is_refused(context)) {
            if !lost.is_refused(context) {
                self.report.lost.add_not_showable(path.to_path_buf(), lost.destination(context));
            }
            self.brought_back.remove(path);
            if let Err(error) = self.documents.update(context, |well, well_context| well.close(path, well_context)) {
                tracing::debug!(%error, "a document that cannot be shown was closed already");
            }
        }
        self.tell(context);
    }

    /// Says in the status bar which documents did not come back, once the solution is loaded and all others were read.
    fn tell(&mut self, context: &mut Context<'_, Self>) {
        if self.report.unread.is_empty() && !self.solution.read(context).is_loading() {
            StatusMessage::set_about_lost_documents(context, mem::take(&mut self.report.lost));
        }
    }

    /// Follows the open documents: when others are open, or in another order, that is written after a while.
    fn documents_changed(&mut self, context: &mut Context<'_, Self>) {
        if !self.report.unread.is_empty() {
            let documents = self.documents.read(context);
            self.report.unread.retain(|path, _| documents.find(path).is_some());
            self.tell(context);
        }
        let arrangement = self.documents.read(context).arrangement();
        if arrangement == self.seen_arrangement || !matches!(self.phase, Phase::Remembering(_)) {
            return;
        }
        self.seen_arrangement = arrangement;
        if self.writing.is_none() {
            self.writing = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                task_context.background_executor().timer(WRITING_DELAY).await;
                let written = service.update(task_context, |this, write_context| {
                    this.writing = None;
                    if let Phase::Remembering(folder) = &this.phase {
                        this.memory.write(folder.clone(), this.open_with(folder, write_context));
                    }
                });
                if written.is_err() {
                    tracing::debug!("the open documents were to be written after their service was gone");
                }
            }));
        }
    }

    /// Remembers what is open with the solution for the last time, and gets ready for the next one.
    fn close(&mut self, context: &Context<'_, Self>) {
        self.write_last(context);
        self.brought_back.clear();
        self.unreachable.clear();
        self.report = ReturnReport::default();
        self.before = BeforeOpening { uses: self.documents.read(context).uses(), workplace: Workplace::current(context) };
    }

    /// Remembers what is open with the solution, unless it is not yet known what was. Files that cannot be read stay remembered only if nothing else has
    /// changed (SOLSTATE-023).
    fn write_last(&mut self, app: &App) {
        self.writing = None;
        let Phase::Remembering(folder) = mem::replace(&mut self.phase, Phase::Closed) else { return };
        let unreachable = mem::take(&mut self.unreachable);
        let mut open = self.open_with(&folder, app);
        let paths: HashSet<PathBuf> = open.documents.documents.iter().map(|document| document.path.clone()).collect();
        if paths == self.brought_back {
            self.unreachable = unreachable;
            open = self.open_with(&folder, app);
        }
        self.memory.write(folder, open);
    }

    /// Writes what is open for the last time, and returns what ends when that is done.
    fn finish(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.write_last(context);
        let finished = self.memory.finish();
        context.background_spawn(async move { finished.await.map_err(|_| "the open documents are not remembered any more".to_owned()) })
    }

    /// Returns the open documents and the tabs with words that belong to the solution whose folder is `folder` (SOLSTATE-029, SOLSTATE-035), but not the
    /// preview (DOCWELL-054), and the documents whose file cannot be read at the moment.
    fn open_with(&self, folder: &SolutionStateFolder, app: &App) -> OpenWork {
        let well = self.documents.read(app);
        let belongs = |tab: &OpenTab<'_>| {
            let is_used = tab.last_use > self.before.uses;
            !tab.is_preview && (is_used || (tab.entry.is_file_document() && folder.is_beside(tab.entry.path())))
        };
        let told = well.tabs().filter(belongs).map(|tab| (tab, tab.entry.words(app)));
        let belonging: Vec<(OpenTab<'_>, Option<TabWords>)> = told.filter(|(tab, words)| tab.entry.is_file_document() || words.is_some()).collect();
        let paths: HashSet<&Path> = belonging.iter().map(|(tab, _)| tab.entry.path()).collect();
        let in_order_of_use = well.recent().iter().map(PathBuf::as_path).filter(|path| paths.contains(path));
        let recency: HashMap<&Path, usize> = in_order_of_use.enumerate().map(|(index, path)| (path, index)).collect();
        let mut documents = Vec::new();
        let mut groups = empty_groups(well);
        let mut groups_of_tabs = Vec::new();
        // The index is the number of documents before the tab until all of them are known.
        let mut tabs = Vec::new();
        for (tab, words) in belonging {
            let (path, is_pinned) = (tab.entry.path(), tab.is_pinned);
            let used = recency.get(path).copied().unwrap_or(usize::MAX);
            let floating = tab.floating.map(|floating| floating.place.to_remembered());
            let group = if tab.floating.is_none() { well.group_of(path).and_then(|group| well.groups().index_of(group)) } else { None };
            if words.is_some() {
                groups_of_tabs.push(group);
            } else if let Some(group) = group.and_then(|index| groups.get_mut(index)) {
                group.documents.push(path.to_path_buf());
            }
            match words {
                Some(words) => tabs.push(RememberedTab { words, index: documents.len(), is_pinned, recency: used, floating }),
                None => documents.push(RememberedDocument { path: path.to_path_buf(), is_pinned, recency: used, place: tab.entry.place(app), floating }),
            }
        }
        for (before, document) in &self.unreachable {
            let index = before.as_ref().and_then(|path| documents.iter().position(|open| open.path == *path)).map_or(0, |index| index + 1);
            documents.insert(index, RememberedDocument { recency: usize::MAX, ..document.clone() });
            for tab in tabs.iter_mut().filter(|tab| tab.index > index) {
                tab.index += 1;
            }
        }
        for (tabs_before, tab) in tabs.iter_mut().enumerate() {
            tab.index += tabs_before;
        }
        for (tab, group) in tabs.iter().zip(groups_of_tabs) {
            if let Some(group) = group.and_then(|index| groups.get_mut(index)) {
                group.tabs.push(tab.index);
            }
        }
        // A group of nothing that belongs to the solution is not one of its groups.
        groups.retain(|group| !group.documents.is_empty() || !group.tabs.is_empty());
        OpenWork { documents: RememberedDocuments { documents }, tabs: RememberedTabs { tabs }, groups: RememberedDocumentGroups { groups } }
    }
}

/// Returns the groups of `well` as they are remembered, in their order, without documents and tabs yet (SOLSTATE-037).
fn empty_groups(well: &DocumentWell) -> Vec<RememberedDocumentGroup> {
    let is_below = well.groups().axis() == Some(SplitAxis::Column);
    let remembered = |group| RememberedDocumentGroup { is_below, share: well.groups().share(group), documents: Vec::new(), tabs: Vec::new() };
    well.groups().ids().map(remembered).collect()
}

/// Returns the place among `groups` of the group of each document, by its path, and of each tab that is no file, by its place among all tabs.
fn places_in(groups: &RememberedDocumentGroups) -> (HashMap<&Path, usize>, HashMap<usize, usize>) {
    let numbered = groups.groups.iter().enumerate();
    let documents = numbered.clone().flat_map(|(index, group)| group.documents.iter().map(move |path| (path.as_path(), index))).collect();
    (documents, numbered.flat_map(|(index, group)| group.tabs.iter().map(move |tab| (*tab, index))).collect())
}

/// A tab that is to come back, behind the path of the document that it stands behind, or in front of all.
type PlacedTab = (Option<PathBuf>, RememberedTab);

/// Returns `tabs`, which are in the order of their indexes among all tabs, each with the last document before it that comes back. `found` are the documents.
fn behind_documents(tabs: Vec<RememberedTab>, found: &[FoundDocument]) -> Vec<PlacedTab> {
    let mut documents = found.iter();
    let (mut before, mut index) = (None, 0_usize);
    let place = |tab: RememberedTab| {
        while index < tab.index
            && let Some(document) = documents.next()
        {
            index += 1;
            if document.presence == FilePresence::Present {
                before = Some(document.document.path.clone());
            }
        }
        index += 1;
        (before.clone(), tab)
    };
    tabs.into_iter().map(place).collect()
}

/// Registers the setting that brings the documents back.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_solution_documents(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &REOPEN_DOCUMENTS).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}
