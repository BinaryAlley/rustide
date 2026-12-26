//! The [`CreationRun`] type.

use std::{
    cell::Cell,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    slice,
};

use gpui::{App, AsyncApp, Entity, Subscription};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{CreateProjectOutcome, LeftOutStep, MessageToHost, OfferedProjectKind};
use rustide_platform::PathSet;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DocumentEntry, Evaluations, FileAccess, OpenSolutionSaves, SaveProblem, SettingsRegistry, SolutionReplacement,
    SolutionService, TextByReader, WaitingAccess, changed_files, follow_changed_files, main_document_well, open_main_at_place,
};
use rustide_workspace::{AddedProject, AgentChange, AgentWriting, ProjectConfigurations, ProjectCreationProgress, SolutionFile};

use crate::{
    creation_ground::CreationGround,
    creation_log::CreationEnd,
    error::{AdditionProblem, CreationProblem},
    followed_creation::{FollowedCreation, KeptFiles},
    host_sentence::{NOT_CREATED, broken_off, no_kind, refused, sdk_failed, tells_of_kind},
    kind_listings::{is_called, is_for_language, is_of_group},
    kind_name::KindName,
    kind_request::{ListedKinds, request_kinds},
    open_solution_work::{NEEDS, OpenSolutionWork},
    project_creation_options::ProjectCreationOptions,
    project_creations::ProjectCreations,
    project_host::ProjectHost,
    solution_writing::{read_written, write_projects},
    stop_signal::{StopReason, StopSignal},
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// The language that is meant when none was given and the kind has it.
const USUAL_LANGUAGE: &str = "C#";

/// The creation of one project from its beginning to its end, in the order of NEWPROJ-094.
#[derive(Debug)]
pub(crate) struct CreationRun {
    /// Where it is recorded.
    pub creations: Entity<ProjectCreations>,
    /// The service with the open solution.
    pub service: Entity<SolutionService>,
    /// How a host is started.
    pub options: ProjectCreationOptions,
    /// What is created.
    pub wanted: WantedCreation,
    /// On whose behalf it goes on: whoever began it, or the agent that answered a person's question.
    pub origin: Rc<Cell<CommandOrigin>>,
    /// Whether a person began it.
    pub is_a_persons: bool,
    /// The kind, once the .NET SDK has said that it offers it.
    pub kind: Option<KindName>,
    /// What happens to the solution.
    pub solution: SolutionStep,
    /// Stops it.
    pub stop: StopSignal,
    /// The files that the host has planned, as long as they do not count as written by an agent.
    pub planned: Vec<PathBuf>,
    /// What an agent writes with it.
    pub writings: Vec<AgentWriting>,
    /// What was done, once the project is in its solution.
    pub done: String,
    /// What was not done after that, and why, in sentences.
    pub not_done: Vec<String>,
    /// What [`SolutionService::closing_count`] was right after the new solution began to open, if it did.
    pub opened_count: Option<u64>,
}

/// What happens to the solution that a created project belongs to.
#[derive(Debug)]
pub(crate) enum SolutionStep {
    /// A new one takes the place of what is open.
    Replace(SolutionReplacement),
    /// The open one gets the project.
    Extend(OpenSolutionWork),
}

/// What a host has created.
#[derive(Debug)]
struct Created {
    /// The project files.
    projects: Vec<PathBuf>,
    /// The solution file that the projects go into.
    solution: PathBuf,
    /// The code file that is opened.
    file_to_open: Option<PathBuf>,
    /// The steps that nobody did.
    left_out_steps: Vec<LeftOutStep>,
}

impl CreationRun {
    /// Stops this when whoever is behind it loses the right to it (NEWPROJ-098), and when the open solution goes that gets the project, as long as the returned
    /// subscriptions are kept.
    pub(crate) fn watch(&self, app: &mut App) -> Vec<Subscription> {
        let (origin, stop) = (Rc::clone(&self.origin), self.stop.clone());
        let check = move |changed_app: &mut App| {
            if let Err(reason) = check_rights(origin.get(), changed_app) {
                stop.stop(StopReason::Refused(reason));
            }
        };
        let mut watching = vec![app.observe_global::<SettingsRegistry>(check.clone()), app.observe_global::<AgentPermissions>(check)];
        if let SolutionStep::Extend(work) = &self.solution {
            watching.push(work.watch(app));
        }
        watching
    }

    /// Creates the project and returns how that ended. The disk is only used on background threads.
    pub(crate) async fn carry_out(&mut self, app: &mut AsyncApp) -> CreationEnd {
        let (host, followed) = match self.ask_host(app).await {
            Ok(asked) => asked,
            Err(problem) => return CreationEnd::Broken { problem, kept: KeptFiles::default() },
        };
        let (mut followed, outcome) = self.follow(&host, followed, app).await;
        let written = match outcome {
            Ok(created) => {
                followed = app
                    .background_executor()
                    .spawn(async move {
                        followed.mark_files();
                        followed
                    })
                    .await;
                self.write(&created, followed.ground().clone(), app).await.map(|solution| (created, solution))
            }
            Err(problem) => Err(problem),
        };
        match written {
            Ok((created, solution)) => {
                let executor = app.background_executor().clone();
                let ending = app.background_executor().spawn(async move {
                    host.end(executor, drop).await;
                });
                ending.detach();
                // Everything is written, and what is read from now on is known to be the agent's.
                self.writings.clear();
                self.finish(created, solution, app).await
            }
            Err(problem) => {
                host.cancel();
                CreationEnd::Broken { problem, kept: self.clean_up(host, followed, app).await }
            }
        }
    }

    /// Does everything up to the request to create: looks at the disk, finds the kind, and asks about unsaved work.
    ///
    /// # Errors
    ///
    /// Returns why nothing is created. Nothing was written then.
    async fn ask_host(&mut self, app: &mut AsyncApp) -> Result<(ProjectHost, FollowedCreation), CreationProblem> {
        self.check_disk(app).await?;
        let listed = request_kinds(&self.options, &self.wanted.project_folder, self.is_an_agents(), &self.stop, app).await?;
        let kind = self.kind_among(listed)?;
        let name = KindName::of(&kind);
        // From here on it is the kind that was found, however the command has called it.
        self.wanted.kind.clone_from(&name.kind);
        self.wanted.language.clone_from(&name.language);
        self.wanted.group.clone_from(&name.group);
        self.kind = Some(name);
        let language = kind.language.clone();
        app.update(|log_app| self.creations.update(log_app, |creations, _| creations.log_mut().set_language(language)));
        self.save_unsaved(app).await?;
        // Somebody may have thought about the answer for long, so no host is started for a place that is not the agent's any more (NEWPROJ-098).
        self.check_disk(app).await?;
        let host = ProjectHost::start(&self.options);
        self.stop.or_stopped(host.ready()).await?.map_err(|reason| CreationProblem::Failed(broken_off(reason)))?;
        let (wanted, access) = (self.wanted.clone(), self.access(app));
        let noted = app.background_executor().spawn(async move { CreationGround::note(&wanted, &access) });
        let ground = self.stop.or_stopped(noted).await?.map_err(CreationProblem::failed)?;
        app.update(|check_app| check_rights(self.origin.get(), check_app)).map_err(CreationProblem::failed)?;
        let request = self.wanted.request(&kind, &self.options, self.is_an_agents());
        host.send(MessageToHost::CreateProjectRequest(request.clone()));
        Ok((host, FollowedCreation::new(request, ground)))
    }

    /// Looks at what only the disk knows (NEWPROJ-094).
    ///
    /// # Errors
    ///
    /// Returns what is in the way, or that this was stopped.
    async fn check_disk(&self, app: &AsyncApp) -> Result<(), CreationProblem> {
        let (wanted, access) = (self.wanted.clone(), self.access(app));
        let checked = app.background_executor().spawn(async move { CreationGround::check(&wanted, &access) });
        self.stop.or_stopped(checked).await?.map_err(CreationProblem::failed)
    }

    /// Returns the kind among `listed` that is wanted (NEWPROJ-089, NEWPROJ-117).
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    fn kind_among(&self, listed: ListedKinds) -> Result<OfferedProjectKind, CreationProblem> {
        let WantedCreation { kind: name, language, group, .. } = &self.wanted;
        let is_named = |kind: &OfferedProjectKind| group.as_ref().map_or_else(|| is_called(kind, name), |group| is_of_group(kind, group));
        let rows: Vec<OfferedProjectKind> = listed.kinds.into_iter().filter(is_named).collect();
        let is_offered = !rows.is_empty();
        let found = if let Some(language) = language {
            rows.into_iter().find(|kind| is_for_language(kind, language))
        } else if group.is_some() {
            rows.into_iter().find(|kind| kind.language.is_none())
        } else {
            let usual = rows.iter().position(|kind| is_for_language(kind, USUAL_LANGUAGE)).unwrap_or_default();
            rows.into_iter().nth(usual)
        };
        let missing = || no_kind(name, language.as_deref().filter(|_| is_offered), &listed.sdk_version);
        found.ok_or_else(|| CreationProblem::Failed(self.without_kind(missing())))
    }

    /// Has unsaved work saved, or given up as far as a new solution closes it. From an answer on everything is done on behalf of whoever counts as giving it.
    ///
    /// # Errors
    ///
    /// Returns that somebody chose Cancel, or why it cannot go on.
    async fn save_unsaved(&mut self, app: &mut AsyncApp) -> Result<(), CreationProblem> {
        match &mut self.solution {
            SolutionStep::Replace(replacement) => {
                let saved = self.stop.or_stopped(replacement.ask_about_unsaved(app)).await?;
                self.origin.set(replacement.origin());
                saved.map_err(|problem| match problem {
                    SaveProblem::Cancelled(_) => CreationProblem::Cancelled,
                    SaveProblem::Failed(reason) => CreationProblem::Failed(self.about_documents(reason, "The unsaved changes could not be saved.")),
                })?;
            }
            SolutionStep::Extend(work) => {
                self.stop.or_stopped(work.save_unsaved(app)).await??;
                self.origin.set(work.origin);
            }
        }
        Ok(())
    }

    /// Follows what `host` says until it has created everything, or until the creation breaks off. Returns what is known of the creation then.
    async fn follow(&mut self, host: &ProjectHost, mut followed: FollowedCreation, app: &mut AsyncApp) -> (FollowedCreation, Result<Created, CreationProblem>) {
        loop {
            let message = match self.stop.or_stopped(host.next()).await {
                Ok(Ok(message)) => message,
                Ok(Err(reason)) => return (followed, Err(CreationProblem::Failed(broken_off(reason)))),
                Err(reason) => return (followed, Err(reason.into())),
            };
            let had_plan = followed.plan().is_some();
            // This must not be given up in the middle, because what is known of the creation is in it.
            let taken = app.background_executor().spawn(async move {
                let progress = followed.take(message);
                (followed, progress)
            });
            let progress;
            (followed, progress) = taken.await;
            if !had_plan && let Some(plan) = followed.plan() {
                // The files count as the agent's before the first of them is written (MCPOPTIONS-061).
                self.planned = plan.files.iter().map(PathBuf::from).collect();
                self.note_files(app);
            }
            match progress {
                ProjectCreationProgress::Nothing => {}
                ProjectCreationProgress::Broken { reason } => return (followed, Err(CreationProblem::Failed(broken_off(reason)))),
                ProjectCreationProgress::Ended(outcome) => return (followed, self.created(outcome)),
            }
        }
    }

    /// Notes the planned files as written by an agent, once an agent is behind this: from the plan on, or since it has answered a person's question
    /// (NEWPROJ-098).
    fn note_files(&mut self, app: &mut AsyncApp) {
        if self.is_an_agents() && !self.planned.is_empty() {
            let change = AgentChange::of_files(mem::take(&mut self.planned));
            let note = |origin_app: &mut App| Evaluations::note_writing(origin_app, change);
            self.writings.extend(app.update(|note_app| CommandDispatcher::run_for(note_app, self.origin.get(), note)));
        }
    }

    /// Returns what was created, as `outcome` of the host says it.
    ///
    /// # Errors
    ///
    /// Returns why nothing was.
    fn created(&self, outcome: CreateProjectOutcome) -> Result<Created, CreationProblem> {
        let failure = match outcome {
            CreateProjectOutcome::Created { project_paths, solution_path, file_to_open, left_out_steps } => {
                let solution = match &self.wanted.solution {
                    SolutionPlace::New { .. } => solution_path.map(PathBuf::from),
                    SolutionPlace::Open { file, .. } => Some(file.clone()),
                };
                let projects = project_paths.into_iter().map(PathBuf::from).collect();
                let file_to_open = file_to_open.map(PathBuf::from);
                let created = solution.map(|solution| Created { projects, solution, file_to_open, left_out_steps });
                return created.ok_or_else(|| CreationProblem::Failed(broken_off("The language host created no solution.".to_owned())));
            }
            CreateProjectOutcome::Refused { reason } if tells_of_kind(&reason) => self.without_kind(refused(reason)),
            CreateProjectOutcome::Refused { reason } => refused(reason),
            CreateProjectOutcome::Cancelled => broken_off("The language host broke off creating the project.".to_owned()),
            CreateProjectOutcome::Failed { message } => sdk_failed(&message),
        };
        Err(CreationProblem::Failed(failure))
    }

    /// Writes the projects of `created` into the solution file. Once that begins, nobody can stop the creation any more (NEWPROJ-096).
    ///
    /// # Errors
    ///
    /// Returns why the file was not written. It is as it was then. When it was written and only cannot be read, that is in the inner result, because the
    /// creation has succeeded then and nothing may be taken away.
    async fn write(&mut self, created: &Created, ground: CreationGround, app: &mut AsyncApp) -> Result<Result<SolutionFile, String>, CreationProblem> {
        if matches!(self.solution, SolutionStep::Extend(_)) {
            // The solution file can have been changed since the first time.
            self.save_unsaved(app).await?;
            self.note_files(app);
        }
        let ((access, following), saves, under_way) = app.update(|write_app| {
            let origin = self.origin.get();
            self.stop.check()?;
            check_rights(origin, write_app).map_err(CreationProblem::failed)?;
            self.stop.pass_last_moment()?;
            // Rustide waits for the file when it exits, as for one that is saved.
            let under_way = DocumentEntry::saves(write_app).begin();
            Ok::<_, CreationProblem>(CommandDispatcher::run_for(write_app, origin, |origin_app| {
                (WaitingAccess::follow_with(origin_app, NEEDS), OpenSolutionSaves::now(origin_app), under_way)
            }))
        })?;
        let (wanted, solution, projects) = (self.wanted.clone(), created.solution.clone(), created.projects.clone());
        let written = app.background_executor().spawn(async move {
            wanted.check_on_disk(&access.files()).map_err(AdditionProblem::Failed)?;
            if !ground.is_unmoved() {
                let reason = "The folder of the project leads to another place than before, so the solution file was not changed.";
                return Err(AdditionProblem::Failed(reason.to_owned()));
            }
            let added = |path: PathBuf| AddedProject { configurations: ProjectConfigurations::read(&path), solution_folder: wanted.solution_folder(), path };
            write_projects(&solution, &projects.into_iter().map(added).collect::<Vec<_>>(), &access, &saves)?;
            Ok(read_written(&solution))
        });
        let written = written.await;
        drop((following, under_way));
        Ok(written?)
    }

    /// Opens the new solution, or has the open one take the projects in, and opens the code file (NEWPROJ-043). Whatever fails now does not undo the creation.
    async fn finish(&mut self, created: Created, solution: Result<SolutionFile, String>, app: &mut AsyncApp) -> CreationEnd {
        self.done = format!("{} was created.", self.wanted.name);
        if !created.left_out_steps.is_empty() {
            self.done.push_str(" A step that this kind of project asks for was not done.");
        }
        let file = created.solution.clone();
        app.update(|log_app| self.creations.update(log_app, |creations, _| creations.log_mut().set_solution(file)));
        let left_out_steps = created.left_out_steps.clone();
        let shown = match &mut self.solution {
            SolutionStep::Replace(replacement) => {
                let opened = replacement.open(created.solution.clone(), app).await;
                self.origin.set(replacement.origin());
                if opened.is_ok() {
                    self.opened_count = Some(app.update(|count_app| self.service.read(count_app).closing_count()));
                }
                self.note_files(app);
                match opened {
                    Ok(()) => self.show_new(&created, app).await,
                    Err(problem) => Err(format!("Its solution was not opened. {}", problem.into_message())),
                }
            }
            SolutionStep::Extend(work) => {
                app.update(|tab_app| {
                    if let Some(documents) = main_document_well(tab_app) {
                        // A tab with the solution file shows what is in it now (FILEOP-094).
                        follow_changed_files(&documents, slice::from_ref(&created.solution), tab_app);
                    }
                });
                let taken = solution.map(|changed| {
                    app.update(|taking_app| {
                        let is_open = work.is_solution_open(taking_app);
                        if is_open {
                            CommandDispatcher::run_for(taking_app, self.origin.get(), |origin_app| {
                                self.service.update(origin_app, |service, context| service.take_changed_solution(changed, context));
                                self.not_done.extend(work.restore_packages(origin_app));
                            });
                        }
                        is_open
                    })
                });
                match taken {
                    Ok(true) => self.open_code_file(&created, app).await,
                    Ok(false) => Ok(()),
                    Err(reason) => Err(reason),
                }
            }
        };
        self.not_done.extend(shown.err());
        CreationEnd::Succeeded { message: self.success(), left_out_steps }
    }

    /// Returns what there is to say about the creation after it has succeeded: what was done, and then what was not and why.
    fn success(&self) -> TextByReader {
        if self.not_done.is_empty() {
            return TextByReader::new(self.done.clone());
        }
        self.about_documents(format!("{} {}", self.done, self.not_done.join(" ")), &format!("{} Not everything after that could be done.", self.done))
    }

    /// Waits until the new solution has loaded, if it was opened and stays open, and returns what there is to say about the creation then: the same as before,
    /// or also why the solution could not be loaded (NEWPROJ-101).
    pub(crate) async fn wait_for_load(&mut self, app: &AsyncApp) -> Option<TextByReader> {
        let count = self.opened_count?;
        wait_for(&self.service, app, move |service| !service.is_loading() || service.closing_count() != count).await;
        let (is_open, failure) = app.update(|read_app| {
            let service = self.service.read(read_app);
            (service.closing_count() == count, service.load_failure().map(str::to_owned))
        });
        if !is_open {
            return None;
        }
        self.not_done.extend(failure);
        Some(self.success())
    }

    /// Waits until the new solution was read, tells that it has the projects of `created`, and opens the code file. It does not wait for the projects.
    ///
    /// # Errors
    ///
    /// Returns what was not done.
    async fn show_new(&self, created: &Created, app: &mut AsyncApp) -> Result<(), String> {
        let count = app.update(|count_app| self.service.read(count_app).closing_count());
        wait_for(&self.service, app, move |service| service.session().is_some() || !service.is_loading() || service.closing_count() != count).await;
        let is_open = app.update(|tell_app| {
            let service = self.service.read(tell_app);
            if service.closing_count() != count || service.session().is_none() {
                return false;
            }
            for project in created.projects.clone() {
                self.service.update(tell_app, |told, context| told.tell_created(project, context));
            }
            true
        });
        if is_open { self.open_code_file(created, app).await } else { Ok(()) }
    }

    /// Opens the code file of `created` with the caret at its start, if the kind names one and whoever is behind this may still use it.
    ///
    /// # Errors
    ///
    /// Returns that it was not opened.
    async fn open_code_file(&self, created: &Created, app: &mut AsyncApp) -> Result<(), String> {
        let Some(file) = created.file_to_open.clone() else { return Ok(()) };
        let (access, checked) = (self.access(app), file.clone());
        if !access.is_unrestricted() {
            app.background_executor().spawn(async move { access.check_on_disk(&checked) }).await?;
        }
        let opened = app.update(|open_app| {
            check_rights(self.origin.get(), open_app)?;
            CommandDispatcher::run_for(open_app, self.origin.get(), |origin_app| open_main_at_place(&file, None, origin_app))
        });
        opened.map_err(|reason| format!("Its code file was not opened. {reason}"))
    }

    /// Ends `host` and takes away what the creation has left, which `followed` knows (NEWPROJ-095). Returns what stayed.
    async fn clean_up(&self, host: ProjectHost, mut followed: FollowedCreation, app: &AsyncApp) -> KeptFiles {
        let executor = app.background_executor().clone();
        let ending = app.background_executor().spawn(async move {
            let has_ended = host.end(executor, |message| drop(followed.take(message))).await;
            (followed, has_ended)
        });
        let (at_the_end, has_ended) = ending.await;
        let (unsaved, access) = app.update(|read_app| (unsaved_files(read_app), FileAccess::of(read_app, self.origin.get())));
        // While the host can still write, nobody knows what it leaves.
        let cleaned = async move { if has_ended { at_the_end.take_away(&unsaved, &access) } else { at_the_end.keep_all() } };
        app.background_executor().spawn(cleaned).await
    }

    /// Returns `text`, which can name any document that a person has open, with `other` in its place for agents when a person has begun this.
    fn about_documents(&self, text: String, other: &str) -> TextByReader {
        let told = TextByReader::new(text);
        if self.is_a_persons { told.or_for_agents(other) } else { told }
    }

    /// Returns `text`, which tells something of the kind of project, as agents may read it: the kind that a person has chosen can be the user's own.
    fn without_kind(&self, text: TextByReader) -> TextByReader {
        if self.is_a_persons { TextByReader::new(text.text()).or_for_agents(NOT_CREATED) } else { text }
    }

    /// Returns which files may be used now by whoever is behind this.
    fn access(&self, app: &AsyncApp) -> FileAccess {
        app.update(|access_app| FileAccess::of(access_app, self.origin.get()))
    }

    /// Returns whether an agent is behind this.
    fn is_an_agents(&self) -> bool {
        matches!(self.origin.get(), CommandOrigin::Agent(_))
    }
}

/// Checks that `origin` may still have a project created and loaded (MCPOPTIONS-041).
///
/// # Errors
///
/// Returns what the agent is told that may not.
fn check_rights(origin: CommandOrigin, app: &mut App) -> Result<(), String> {
    CommandDispatcher::run_for(app, origin, |origin_app| AgentPermissions::check_going_on(origin_app, NEEDS))
}

/// Returns the files that have unsaved changes, in an editor or in a feature.
fn unsaved_files(app: &App) -> PathSet {
    let mut unsaved: PathSet = changed_files(app).into_iter().collect();
    if let Some(documents) = main_document_well(app) {
        let changed = documents.read(app).documents().into_iter().filter(|document| document.is_dirty(app)).map(DocumentEntry::path);
        unsaved.extend(changed.map(Path::to_path_buf));
    }
    unsaved
}

/// Waits until `is_met` holds for the state of `service`.
async fn wait_for(service: &Entity<SolutionService>, app: &AsyncApp, is_met: impl Fn(&SolutionService) -> bool) {
    let (told, changes) = async_channel::bounded(1);
    let _watching = app.update(|watch_app| {
        watch_app.observe(service, move |_, _| {
            if told.try_send(()).is_err() {
                tracing::trace!("a change of the solution is waiting to be looked at already");
            }
        })
    });
    while !app.update(|read_app| is_met(service.read(read_app))) {
        if changes.recv().await.is_err() {
            return;
        }
    }
}
