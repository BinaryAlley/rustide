//! Adding references between projects and removing them in the Solution Explorer: which projects are meant, what is asked first, and the operation that changes
//! the project file (REFS-001 to REFS-023, REFS-051, REFS-052).
//!
//! What can be told from the solution in memory is checked at once. Everything that asks the disk runs in the background (AGENTS.md rule 24). The operation
//! keeps whoever started it, so that an agent's operation counts as the agent's to its end (MCPOPTIONS-055).

use std::{
    iter,
    path::{Path, PathBuf},
    slice,
    sync::{Arc, atomic::AtomicBool},
};

use gpui::{App, AppContext as _, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentPermission, CommandArguments, CommandOrigin};
use rustide_platform::{PathSet, is_same_path, normalize_lexically, plain_path};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DELETE_FILES, DocumentEntry, FileAccess, OpenSolutionSaves, Question, QuestionAnswer, QuestionKind, QuestionService,
    SaveProblem, SavePurpose, StatusMessage, SystemEncoding, WaitingAccess, follow_changed_files, main_document_well, open_document, permission_refusal,
    restore_packages_after_change, save_documents,
};
use rustide_workspace::{DependencyGroupKind, NodeId, NodeKey, NodeKind, ProjectKind, ProjectReferences, ProjectState, SolutionNode, TextFile};

use crate::{
    SolutionExplorer,
    file_operations::{FileOperationKind, OperationResult},
    forwarded_commands::{can_uninstall_packages, needs_of_uninstalling, uninstall_package},
    item_creation::CreationEnd,
    reference_change::{NOT_CHANGED, ReferenceChange, ReferenceWork, project_name, projects_named_in},
    reference_facts::{add_projects, evaluated_references},
    reference_rows::OtherProject,
    solution_explorer::{no_selection, no_solution},
    tree_paths::path_at_or_above,
};

/// The answer after which the project file is saved and then changed.
pub(crate) const SAVE: QuestionAnswer = QuestionAnswer { id: "save", permissions: &[], is_default: false, is_way_out: false };

/// The answer after which nothing happens.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// What is asked before a project file with unsaved edits is changed (FILEOP-094). Its answers need nothing more than the command that asked, which is checked
/// again for whoever answers.
pub(crate) const SAVE_PROJECT_FILE: QuestionKind = QuestionKind {
    id: "solution-explorer.save-project-file",
    description: "Whether a project file with unsaved edits is saved, so that an operation can change it.",
    answers: &[SAVE, CANCEL],
    user_only: None,
};

/// What Remove says about everything but a link, a reference to a project and a package (REFS-023, FILEOP-170).
const ONLY_REFERENCES: &str = "Only links and references to projects and packages can be removed so far.";

/// What is known about the selected reference to a project: whether its project file names it itself (REFS-021).
#[derive(Debug)]
pub(crate) struct SelectedReference {
    /// Whether it is known that the file does not name it, so that it cannot be removed.
    is_from_elsewhere: bool,
    /// The task that reads the project file.
    _reading: Task<()>,
}

/// A project of the solution, as a node of the tree leads to it.
struct FoundProject {
    /// The project.
    project: OtherProject,
    /// Whether it is loaded, or why it can get no references.
    loaded: Result<(), String>,
}

impl SolutionExplorer {
    /// Returns the file of the project that the node with the key `key`, or the selected one, is or is in, loaded or not.
    pub(crate) fn project_file_of(&self, key: Option<&str>, app: &App) -> Result<PathBuf, String> {
        self.project_of(key, app).map(|found| found.project.path)
    }

    /// Returns the file of the project that the node with the key `key`, or the selected one, refers to, spelled as the solution has it (SECTX-033).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, that the node is no reference to a project, or that the solution does not have that project.
    pub(crate) fn referenced_project(&self, key: Option<&str>, app: &App) -> Result<PathBuf, String> {
        let node_id = self.node_or_selected(key)?;
        let node = self.shown_tree().and_then(|shown| shown.node(node_id)).ok_or_else(no_selection)?;
        let (NodeKind::Dependency(DependencyGroupKind::Projects), Some(path)) = (node.kind(), node.path()) else {
            return Err(format!("{} is not a reference to a project.", node.text()));
        };
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let known = session.solution().project_paths().into_iter().find(|project| is_same_path(project, path));
        known.ok_or_else(|| format!("{} is not a project of the open solution.", node.text()))
    }

    /// Returns the project that the node with the key `key`, or the selected one, is or is in (REFS-051). The project of a document that has the focus does
    /// not count: what is changed is what the tree shows as selected.
    fn project_of(&self, key: Option<&str>, app: &App) -> Result<FoundProject, String> {
        let shown = self.shown_tree().ok_or_else(no_solution)?;
        let node_id = match key {
            Some(key) => self.find_node(key)?,
            None => shown.only_selected()?,
        };
        let node = shown.node(node_id).ok_or_else(no_selection)?;
        let mut above = iter::successors(Some(node), |below| below.parent().and_then(|parent| shown.node(parent)));
        let found = above.find(|candidate| matches!(candidate.kind(), NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject));
        let path = found.and_then(SolutionNode::path).ok_or_else(|| format!("{} is in no project.", node.text()))?.clone();
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let mut projects = Vec::new();
        add_projects(session.solution().entries(), &mut projects);
        let known = projects.into_iter().find(|project| is_same_path(&project.path, &path));
        let project = known.unwrap_or_else(|| OtherProject { name: project_name(&path), path });
        if ProjectKind::is_container_project(&project.path) {
            let refused = Err(format!("{} is a container project, which has no references to projects.", project.name));
            return Ok(FoundProject { project, loaded: refused });
        }
        let loaded = match session.project_state(&project.path) {
            Some(ProjectState::Loaded(_)) => Ok(()),
            Some(ProjectState::Loading) => Err(format!("{} is still loading.", project.name)),
            Some(ProjectState::Unloaded) => Err(format!("{} is unloaded, so it cannot get references. Reload the project first.", project.name)),
            Some(ProjectState::Failed { .. } | ProjectState::Outdated { .. }) | None => {
                Err(format!("{} is not loaded, so it cannot get references.", project.name))
            }
        };
        Ok(FoundProject { project, loaded })
    }

    /// Returns why no references can be added now, if that is so, whatever the project is.
    pub(crate) fn check_can_add_references(&self, app: &App) -> Result<(), String> {
        self.check_can_operate(app)?;
        if self.references.is_some() { Err("The dialog for references is open already.".to_owned()) } else { Ok(()) }
    }

    /// Returns whether the selected node is in a project that can get references now.
    pub(crate) fn can_add_references_here(&self, app: &App) -> bool {
        self.check_can_add_references(app).is_ok() && self.project_of(None, app).is_ok_and(|found| found.loaded.is_ok())
    }

    /// Adds the references that `arguments` name, or opens the dialog when they name none (REFS-001, REFS-051). Returns the number of the operation that this
    /// started, if it did.
    pub(crate) fn add_project_reference(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.begin_adding_references(arguments, context).map_err(|reason| self.refused_change(arguments.get("node"), reason, context))
    }

    /// Returns `reason`, for which the references of the project of the node with the key `key`, or the selected one, were not changed, as the command's
    /// reason: an agent that may not use that project, or another one that it names, reads another sentence (REFS-056).
    fn refused_change(&self, key: Option<&str>, reason: String, context: &mut Context<'_, Self>) -> String {
        let node = self.shown_tree().and_then(|shown| Some((shown, key.map_or_else(|| shown.selected(), |named| self.find_node(named).ok())?)));
        let own = node.and_then(|(shown, node_id)| path_at_or_above(shown.solution_tree(), node_id));
        self.refused_naming(own, reason, context)
    }

    /// Returns `reason`, which can name `own` and other projects of the solution, as the reason of the command that runs (REFS-056).
    pub(crate) fn refused_naming(&self, own: Option<PathBuf>, reason: String, context: &mut Context<'_, Self>) -> String {
        let others = projects_named_in(&reason, self.solution.read(context).session(), &FileAccess::now(context));
        CommandDispatcher::reason_naming_files(context, reason, own.into_iter().chain(others).collect(), NOT_CHANGED)
    }

    /// Does what [`Self::add_project_reference`] says.
    fn begin_adding_references(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let access = FileAccess::now(context);
        let FoundProject { project, loaded } = self.project_of(arguments.get("node"), context)?;
        // Whoever may not use the project is told nothing else about it.
        access.check(&project.path, None)?;
        loaded?;
        let Some(text) = arguments.get("projects") else {
            self.open_references(project, context)?;
            return Ok(None);
        };
        let added = self.projects_called(text, &project, &access, context)?;
        if added.is_empty() {
            return Ok(None);
        }
        self.change_references(ReferenceChange { project: project.path, added, removed: Vec::new(), is_from_dialog: false }, context)
    }

    /// Returns the project files that `text` names for `project`, by their names or paths, without those that it references already.
    fn projects_called(&self, text: &str, project: &OtherProject, access: &FileAccess, app: &App) -> Result<Vec<PathBuf>, String> {
        let session = self.solution.read(app).session().ok_or_else(no_solution)?;
        let mut projects = Vec::new();
        add_projects(session.solution().entries(), &mut projects);
        // An agent cannot find out that way which projects there are outside of its folders (REFS-052).
        projects.retain(|candidate| access.check(&candidate.path, None).is_ok() && !ProjectKind::is_container_project(&candidate.path));
        let words: Vec<&str> = text.split(';').map(str::trim).filter(|word| !word.is_empty()).collect();
        if words.is_empty() {
            return Err("Name at least one project.".to_owned());
        }
        let mut known: PathSet = evaluated_references(session, &project.path).into_iter().collect();
        let mut added = Vec::new();
        for word in words {
            let found = project_called(word, &projects, access)?;
            if is_same_path(&found.path, &project.path) {
                return Err(format!("{} cannot reference itself.", project.name));
            }
            if !known.contains(&found.path) {
                known.extend([found.path.clone()]);
                added.push(found.path.clone());
            }
        }
        Ok(added)
    }

    /// Removes the reference to a project that the node named by `arguments` stands for, or the selected one (REFS-020). Returns the number of the operation.
    pub(crate) fn remove(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.begin_removing(arguments, context).map_err(|reason| self.refused_change(arguments.get("node"), reason, context))
    }

    /// Does what [`Self::remove`] says.
    fn begin_removing(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let shown = self.shown_tree().ok_or_else(no_solution)?;
        let nodes = self.nodes_or_selected(arguments)?;
        let [node_id] = nodes.as_slice() else { return Err("Several items can only be removed together when all are links.".to_owned()) };
        let node = shown.node(*node_id).ok_or_else(no_selection)?;
        if node.kind() != NodeKind::Dependency(DependencyGroupKind::Projects) {
            return Err(format!("{} cannot be removed. {ONLY_REFERENCES}", node.text()));
        }
        let name = node.text().to_owned();
        let project = self.project_of(Some(node.key().as_str()), context)?.project;
        FileAccess::now(context).check(&project.path, None)?;
        let session = self.solution.read(context).session().ok_or_else(no_solution)?;
        let referenced: Vec<PathBuf> = referenced_as(&name, &evaluated_references(session, &project.path));
        if referenced.len() > 1 {
            let refused = format!("{} references several projects called {name}.", project.name);
            return Err(format!("{refused} Remove the right one with Add Project Reference..., which shows their paths."));
        }
        self.change_references(ReferenceChange { project: project.path, added: Vec::new(), removed: referenced, is_from_dialog: false }, context)
    }

    /// Returns whether a reference to a project or a package is selected.
    pub(crate) fn is_reference_selected(&self) -> bool {
        self.selected_reference.is_some() || self.package_at(None).is_some()
    }

    /// Returns whether Remove can take out what is selected: a package, or a reference to a project that the project file names itself, as far as is known
    /// (REFS-021, REFS-023), or files that projects only link to (FILEOP-141, FILEOP-170).
    pub(crate) fn can_remove(&self, app: &App) -> bool {
        if self.package_at(None).is_some() {
            return can_uninstall_packages(app);
        }
        if self.can_remove_links_here(app) {
            return true;
        }
        self.check_can_operate(app).is_ok() && self.selected_reference.as_ref().is_some_and(|reference| !reference.is_from_elsewhere)
    }

    /// Finds out whether the project file names the selected reference itself, if one is selected (REFS-021).
    pub(crate) fn follow_selected_reference(&mut self, context: &mut Context<'_, Self>) {
        self.selected_reference = self.read_selected_reference(context);
    }

    /// Starts to read the project file for the selected reference, if one is selected.
    fn read_selected_reference(&self, context: &mut Context<'_, Self>) -> Option<SelectedReference> {
        let shown = self.shown_tree()?;
        let node = shown.node(shown.selected()?)?;
        if node.kind() != NodeKind::Dependency(DependencyGroupKind::Projects) {
            return None;
        }
        let project = self.project_of(Some(node.key().as_str()), context).ok()?.project.path;
        let referenced = referenced_as(node.text(), &evaluated_references(self.solution.read(context).session()?, &project));
        let detection = SystemEncoding::detection(context);
        let reading = context.background_spawn(async move {
            let file = TextFile::read_as(&project, detection).ok()?;
            let named = ProjectReferences::parse(&project, &file.text).ok()?;
            Some(referenced.iter().any(|path| named.check_can_remove(path).is_err()))
        });
        let task = context.spawn(async move |explorer: WeakEntity<Self>, task_context| {
            // A file that cannot be read says nothing about the reference. Remove says then what is wrong with the file.
            let is_from_elsewhere = reading.await.unwrap_or(false);
            let told = explorer.update(task_context, |this, update_context| {
                if let Some(selected) = this.selected_reference.as_mut().filter(|selected| selected.is_from_elsewhere != is_from_elsewhere) {
                    selected.is_from_elsewhere = is_from_elsewhere;
                    update_context.notify();
                }
            });
            if told.is_err() {
                tracing::debug!("the Solution Explorer was gone before a project file was read");
            }
        });
        Some(SelectedReference { is_from_elsewhere: false, _reading: task })
    }

    /// Makes `change`, after asking about unsaved edits of the project file if it has any (FILEOP-094). Returns the number of the operation, or `None` while
    /// the question is open.
    pub(crate) fn change_references(&mut self, change: ReferenceChange, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_can_operate(context)?;
        check_change(&change, context)?;
        match open_document(context, &change.project).filter(|document| document.is_dirty(context)) {
            Some(document) => ask_to_save(change, document, context).map(|()| None),
            None => Ok(Some(self.start_changing(change, context))),
        }
    }

    /// Starts `change` in the background and returns the operation's number.
    fn start_changing(&mut self, change: ReferenceChange, context: &mut Context<'_, Self>) -> u64 {
        let stop = Arc::new(AtomicBool::new(false));
        let origin = CommandDispatcher::origin(context);
        let (project, target, total) = (change.project.clone(), change.file_name(), change.count());
        if let Some(session) = self.solution.read(context).session().cloned() {
            let (waiting, following) = WaitingAccess::follow(context);
            let work = ReferenceWork {
                change,
                session,
                access: FileAccess::now(context),
                waiting,
                saves: OpenSolutionSaves::now(context),
                stop: Arc::clone(&stop),
                under_way: self.operations.under_way().clone(),
            };
            let running = context.background_spawn(async move {
                let end = work.run();
                (work, end)
            });
            let ending = context.spawn(async move |explorer: WeakEntity<Self>, task_context| {
                let (finished, end) = running.await;
                drop(following);
                task_context.update(|app| {
                    if let Some(explorer) = explorer.upgrade() {
                        CommandDispatcher::run_for(app, origin, |origin_app| take_in(&explorer, &finished, end, origin_app));
                    }
                });
            });
            ending.detach();
        }
        let number = self.begin_operation(FileOperationKind::ChangeProjectReferences, target, total, stop, context);
        self.operations.set_target_file(project);
        number
    }

    /// Selects a neighbor of the selected reference if `change` removes that: the next one that stays, or else the one before, or else the node Dependencies
    /// (REFS-020).
    fn select_beside_removed(&mut self, change: &ReferenceChange, context: &mut Context<'_, Self>) {
        for key in self.neighbors_of_removed(change, context) {
            if self.select_node(key.as_str(), context).is_ok() {
                return;
            }
        }
    }

    /// Returns the nodes that can be selected once `change` was made, the best one first, or none when the selected node stays.
    fn neighbors_of_removed(&self, change: &ReferenceChange, app: &App) -> Vec<NodeKey> {
        let Some((shown, node_id)) = self.shown_tree().and_then(|shown| shown.selected().map(|node_id| (shown, node_id))) else { return Vec::new() };
        let is_removed = |candidate: NodeId| {
            let node = shown.node(candidate);
            node.is_some_and(|reference| change.removed.iter().any(|path| project_name(path) == reference.text()))
        };
        let Some(node) = shown.node(node_id).filter(|node| node.kind() == NodeKind::Dependency(DependencyGroupKind::Projects)) else { return Vec::new() };
        let is_in_project = self.project_of(Some(node.key().as_str()), app).is_ok_and(|found| is_same_path(&found.project.path, &change.project));
        if !is_in_project || !is_removed(node_id) {
            return Vec::new();
        }
        let group = node.parent().and_then(|parent| shown.node(parent));
        let siblings = group.map_or(&[][..], SolutionNode::children);
        let place = siblings.iter().position(|sibling| *sibling == node_id).unwrap_or_default();
        let (before, after) = siblings.split_at_checked(place).unwrap_or_default();
        let staying = after.iter().chain(before.iter().rev()).copied().filter(|sibling| !is_removed(*sibling));
        let candidates = staying.chain(group.and_then(SolutionNode::parent));
        candidates.filter_map(|candidate| shown.node(candidate)).map(|candidate| candidate.key().clone()).collect()
    }

    /// Records how the changing of references ended and says so: in the status bar, and in the dialog if it started there. The dialog closes after a success
    /// and stays open with its checks otherwise (REFS-013).
    fn end_changing(&mut self, work: &ReferenceWork, end: CreationEnd, context: &mut Context<'_, Self>) {
        match end {
            CreationEnd::Succeeded => {
                self.operations.set_done(work.change.count());
                self.operations.finish(OperationResult::Succeeded, None);
                if work.change.is_from_dialog {
                    self.close_references(context);
                }
            }
            CreationEnd::Stopped => {
                let message = format!("{} was not changed, because the operation was stopped.", work.change.file_name());
                StatusMessage::set_naming_files(context, message, vec![work.change.project.clone()], NOT_CHANGED);
                self.operations.finish(OperationResult::Stopped, None);
            }
            CreationEnd::Failed(failure) => {
                let named = work.change.files_named_in(&format!("{}: {}", failure.item, failure.message), Some(&work.session), &work.access);
                self.tell_refusal(&work.change, failure.message.clone(), named.clone(), context);
                self.operations.fail(failure, named);
            }
        }
        context.notify();
    }

    /// Says why `change` was not made, in the status bar and in the dialog if it started there. `message` names the projects `named`.
    fn tell_refusal(&mut self, change: &ReferenceChange, message: String, named: Vec<PathBuf>, context: &mut Context<'_, Self>) {
        StatusMessage::set_naming_files(context, message.clone(), named.clone(), NOT_CHANGED);
        if let Some(form) = self.references.as_mut().filter(|_| change.is_from_dialog) {
            form.refuse(message, named);
        }
        context.notify();
    }
}

/// Removes what the node named by `arguments` stands for, or the selected one, in `explorer`: a reference to a project, or a package, which the feature with
/// the NuGet windows uninstalls (REFS-020, REFS-023), or files that projects only link to (FILEOP-170). Returns the number of the operation, if this started
/// one.
///
/// # Errors
///
/// Returns why nothing is removed.
pub(crate) fn remove_node(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let key = arguments.get("node");
    if explorer.read(app).are_links(arguments) {
        return explorer.update(app, |this, context| this.remove_links(arguments, context)).map(Some);
    }
    // Several nodes are named by another argument, and no package is meant then.
    let Some(package) = explorer.read(app).package_at(key).filter(|_| arguments.get("nodes").is_none()) else {
        return explorer.update(app, |this, context| this.remove(arguments, context));
    };
    let project = explorer.read(app).project_file_of(key, app)?;
    uninstall_package(&project, &package, app)
}

/// Returns what an agent needs to remove what the node named by `arguments` stands for, or the selected one, in `explorer`: for a package what uninstalling it
/// needs, and Delete Files for everything else (REFS-023, REFS-051).
pub(crate) fn needs_of_removing(explorer: &SolutionExplorer, arguments: &CommandArguments, app: &App) -> Result<Vec<&'static AgentPermission>, &'static str> {
    let package = explorer.package_at(arguments.get("node")).filter(|_| arguments.get("nodes").is_none());
    package.map_or_else(|| Ok(vec![&DELETE_FILES]), |package| needs_of_uninstalling(&package, app))
}

/// Returns the one of `projects` that `word` names, by its path or by its name in any letter case.
fn project_called<'projects>(word: &str, projects: &'projects [OtherProject], access: &FileAccess) -> Result<&'projects OtherProject, String> {
    let path = written_plainly(Path::new(word));
    let is_meant = |project: &&OtherProject| {
        if path.is_absolute() { is_same_path(&project.path, &path) } else { project.name.to_lowercase() == word.to_lowercase() }
    };
    let mut found = projects.iter().filter(is_meant);
    match (found.next(), found.next()) {
        (Some(project), None) => Ok(project),
        (Some(_), Some(_)) => Err(format!("Several projects are called {word}. Name the one by the full path of its file.")),
        (None, _) if access.is_unrestricted() => Err(format!("{word} is not a project of this solution.")),
        (None, _) => Err(format!("{word} is not a project of this solution, or it lies outside the folders AI agents may use.")),
    }
}

/// Returns `path`, which somebody has given, as the paths of the projects are written, to find the one that it leads to (REFS-054). The disk is not asked:
/// where links decide what a `..` means, the name before it goes. The operation finds out itself where a project file leads before it writes.
pub(crate) fn written_plainly(path: &Path) -> PathBuf {
    plain_path(path).unwrap_or_else(|| normalize_lexically(path))
}

/// Returns those of `references` that the tree shows as `name`.
fn referenced_as(name: &str, references: &[PathBuf]) -> Vec<PathBuf> {
    references.iter().filter(|path| project_name(path) == name).cloned().collect()
}

/// Checks that whoever is responsible now may make `change`: an agent needs its folders for the project file and for each project that is added (REFS-052), and
/// Delete Files to remove something (REFS-051).
fn check_change(change: &ReferenceChange, app: &App) -> Result<(), String> {
    let access = FileAccess::now(app);
    iter::once(&change.project).chain(&change.added).try_for_each(|path| access.check(path, None))?;
    let is_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
    if is_agent && !change.removed.is_empty() && !AgentPermissions::is_on(app, &DELETE_FILES) {
        return Err(permission_refusal(&DELETE_FILES));
    }
    Ok(())
}

/// Returns the question with the title `title` that `origin` is asked before an operation changes the project file called `file_name`, which has unsaved edits
/// (FILEOP-094).
pub(crate) fn question_about_unsaved_edits(title: &'static str, file_name: &str, origin: CommandOrigin) -> Question {
    Question {
        kind: SAVE_PROJECT_FILE.id,
        origin,
        title: title.into(),
        text: format!("{file_name} has unsaved edits, and this operation changes the file.").into(),
        items: Vec::new(),
        note: None,
        labels: vec![(SAVE.id, "Save and Continue".into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Asks whether the unsaved edits of `document`, the project file that `change` is for, are saved, and goes on after that (FILEOP-094).
fn ask_to_save(change: ReferenceChange, document: DocumentEntry, context: &mut Context<'_, SolutionExplorer>) -> Result<(), String> {
    let explorer = context.weak_entity();
    let question = question_about_unsaved_edits("Change Project References", &change.file_name(), CommandDispatcher::origin(context));
    let checked = change.clone();
    let answered = move |answer: &'static str, answer_app: &mut App| {
        if answer == SAVE.id {
            save_and_go_on(explorer, change, document, answer_app);
        }
    };
    QuestionService::ask_with_check(context, question, move |_, check_app| check_change(&checked, check_app), answered)
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Saves `document`, and then makes `change` on behalf of whoever answered the question.
fn save_and_go_on(explorer: WeakEntity<SolutionExplorer>, change: ReferenceChange, document: DocumentEntry, app: &mut App) {
    let checked = change.clone();
    let origin = CommandDispatcher::origin(app);
    let saving = save_documents(vec![document], SavePurpose::before(move |check_app| check_change(&checked, check_app)), app);
    let going_on = app.spawn(async move |task_context| {
        let saved = saving.await;
        let origin = saved.as_ref().map_or(origin, |documents| documents.origin);
        task_context.update(|task_app| {
            let go_on = |this: &mut SolutionExplorer, context: &mut Context<'_, SolutionExplorer>| {
                let outcome = saved.map_err(SaveProblem::into_message).and_then(|_| this.change_references(change.clone(), context));
                if let Err(message) = outcome {
                    let named = change.files_named_in(&message, this.solution.read(context).session(), &FileAccess::now(context));
                    this.tell_refusal(&change, message, named, context);
                }
            };
            if CommandDispatcher::run_for(task_app, origin, |origin_app| explorer.update(origin_app, go_on)).is_err() {
                tracing::debug!("a project file was saved after the Solution Explorer was gone");
            }
        });
    });
    going_on.detach();
}

/// Brings what `work` changed into the solution, with a neighbor of a removed reference selected first, has the packages restored, and records how it ended.
/// When nothing may be restored, the change has succeeded all the same (REFS-011).
fn take_in(explorer: &Entity<SolutionExplorer>, work: &ReferenceWork, end: CreationEnd, app: &mut App) {
    let change = &work.change;
    let mut refusal = None;
    if end == CreationEnd::Succeeded {
        if let Some(documents) = main_document_well(app) {
            // A tab with the project file shows what is in it now (FILEOP-094).
            follow_changed_files(&documents, slice::from_ref(&change.project), app);
        }
        let solution = explorer.update(app, |this, context| {
            this.select_beside_removed(change, context);
            // Before the solution is told: when it has to wait for a person, it says so, and that stays (REFS-053).
            StatusMessage::set(context, StatusMessage::READY);
            this.solution.clone()
        });
        let is_known = solution.update(app, |service, context| service.change_references(&change.project, &change.added, &change.removed, context));
        // The packages of a solution that was opened meanwhile have not changed.
        if is_known {
            refusal = restore_packages_after_change(app, |reason, tell_app| {
                StatusMessage::set(tell_app, format!("The references were changed, but the packages were not restored. {reason}"));
            });
        }
    }
    explorer.update(app, |this, context| {
        this.end_changing(work, end, context);
        if let Some(reason) = refusal {
            this.operations.set_restore_refusal(reason);
        }
    });
}
