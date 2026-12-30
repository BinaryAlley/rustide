//! The [`ReferenceCounting`] type.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{App, Entity, Global, Task, WeakEntity};
use rustide_editor::EditorModel;
use rustide_language::LanguageServiceError;
use rustide_text::ByteOffset;
use rustide_user_interface::{HintParts, LanguageKnowledge};

use crate::{EditorView, failed_requests::FailedRequests, reference_hints::HintReach};

/// How long nobody must have edited anything before the numbers are asked for again (REFHINT-013).
const QUIET_TIME: Duration = Duration::from_secs(2);

/// The highest number a hint shows; of more it only says so (REFHINT-002).
const COUNT_LIMIT: u32 = 99;

/// The one place from where all editors ask how often declarations are used, one request at a time for the whole application, those in view first
/// (REFHINT-012).
///
/// A number belongs to a state of the code. Any edit in an open document and anything new the language services know make a new state, in which the numbers in
/// view are asked for again. In the same way it asks which methods use the members, in the projects that a feature names (REFHINT-034).
#[derive(Debug, Default)]
pub(crate) struct ReferenceCounting {
    /// The editors with an open text.
    editors: Vec<WeakEntity<EditorView>>,
    /// The number of the state of the code.
    code_state: u64,
    /// The number of the state of the code together with [`Self::projects`].
    caller_state: u64,
    /// The files of the projects in which callers are looked for.
    projects: Arc<[PathBuf]>,
    /// What the language services knew in it, by the number of changes.
    knowledge: u64,
    /// When the last edit was.
    last_edit: Option<Instant>,
    /// The request under way. Dropping it cancels it.
    running: Option<RunningCount>,
    /// Waits for [`QUIET_TIME`] or the pause after a lost answer to pass.
    waiting: Option<Task<()>>,
    /// The answers that were lost in a row in this state of the code (REFHINT-015).
    lost: FailedRequests,
}

/// What is asked about a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    /// How often it is used.
    Count,
    /// Which methods use it.
    Callers,
}

/// A request under way.
#[derive(Debug)]
struct RunningCount {
    /// The editor it is for.
    editor: WeakEntity<EditorView>,
    /// Where the name it is about begins in the text of that editor.
    name: ByteOffset,
    /// Takes the answer.
    _task: Task<()>,
}

impl Global for ReferenceCounting {}

impl ReferenceCounting {
    /// Counts for `editor`, too, until it is closed.
    pub(crate) fn add_editor(editor: WeakEntity<EditorView>, app: &mut App) {
        app.default_global::<Self>().editors.push(editor);
    }

    /// Notes that the text of an open document has changed: what is being counted is given up, and the numbers are asked for again after [`QUIET_TIME`]
    /// (REFHINT-013).
    pub(crate) fn text_changed(app: &mut App) {
        let now = app.background_executor().now();
        let counting = app.default_global::<Self>();
        counting.begin_state();
        counting.last_edit = Some(now);
        counting.waiting = None;
    }

    /// Notes that a language service was started anew, so that what failed can be asked for again (REFHINT-015).
    pub(crate) fn service_restarted(app: &mut App) {
        app.default_global::<Self>().begin_state();
    }

    /// Gives up a request that nobody needs any more, and makes the next one when none is under way. Costs next to nothing when there is none to make.
    pub(crate) fn go_on(app: &mut App) {
        if LanguageKnowledge::is_loading(app) {
            // The numbers would be those of each file alone. What is under way is given up, and whoever observes the knowledge comes here again afterwards.
            app.default_global::<Self>().running = None;
            return;
        }
        let knowledge = LanguageKnowledge::change_count(app);
        let counting = app.default_global::<Self>();
        if counting.knowledge != knowledge {
            counting.knowledge = knowledge;
            counting.begin_state();
        }
        counting.editors.retain(|editor| editor.upgrade().is_some());
        Self::follow_projects(app);
        let followed = app.default_global::<Self>();
        let (code_state, caller_state, has_projects) = (followed.code_state, followed.caller_state, !followed.projects.is_empty());
        let editors: Vec<Entity<EditorView>> = followed.editors.iter().filter_map(WeakEntity::upgrade).collect();
        let running = followed.running.as_ref().map(|running| (running.editor.clone(), running.name));
        if let Some((editor, name)) = running {
            if editor.upgrade().is_some_and(|counted| counted.read(app).wants_count_of(name)) {
                return;
            }
            app.default_global::<Self>().running = None;
        }
        let first_in = |reach| {
            let to_count = editors.iter().find_map(|editor| Some((editor.clone(), editor.read(app).next_to_count(code_state, reach)?, Question::Count)));
            let to_find =
                || editors.iter().find_map(|editor| Some((editor.clone(), editor.read(app).next_to_find_callers(caller_state, reach)?, Question::Callers)));
            to_count.or_else(|| has_projects.then(to_find).flatten())
        };
        let Some((editor, name, question)) = first_in(HintReach::InView).or_else(|| first_in(HintReach::BelowView)) else { return };
        if !Self::has_to_wait(editor.read(app).service_run(), app) {
            match question {
                Question::Count => Self::ask(&editor, name, code_state, app),
                Question::Callers => Self::ask_for_callers(&editor, name, caller_state, app),
            }
        }
    }

    /// Takes over the projects that the feature with parts names now. Other ones make a new state for the callers.
    fn follow_projects(app: &mut App) {
        let projects = HintParts::of(app).map_or_default(|parts| (parts.caller_projects)(app));
        let counting = app.default_global::<Self>();
        if counting.projects != projects {
            counting.projects = projects;
            counting.caller_state = counting.caller_state.saturating_add(1);
            counting.running = None;
        }
    }

    /// Asks which methods of the projects use the member with the name at `name` in `editor`, notes the answer there, and goes on.
    fn ask_for_callers(editor: &Entity<EditorView>, name: ByteOffset, caller_state: u64, app: &mut App) {
        let projects = Arc::clone(&app.default_global::<Self>().projects);
        let asked = editor.update(app, |view, _| {
            let snapshot = view.model().map(EditorModel::snapshot)?;
            Some((snapshot.version(), view.language_document()?.find_callers(&snapshot, name, &projects)))
        });
        let Some((version, request)) = asked else { return };
        let weak_editor = editor.downgrade();
        let task = app.spawn(async move |task_app| {
            let answer = request.await;
            task_app.update(|answer_app| {
                answer_app.default_global::<Self>().running = None;
                if !Self::asks_again(answer.as_ref().err(), &weak_editor, answer_app) {
                    let noted = weak_editor.update(answer_app, |view, context| view.take_callers((name, version), answer, caller_state, context));
                    if let Err(error) = noted {
                        tracing::debug!(%error, "an editor closed before the callers of its members were found");
                    }
                }
                Self::go_on(answer_app);
            });
        });
        app.default_global::<Self>().running = Some(RunningCount { editor: editor.downgrade(), name, _task: task });
    }

    /// Returns whether an answer with `error` for `editor` was lost and is to be asked for again after a pause: it says nothing about the code, and maybe
    /// nothing changes that would have it asked for again (REFHINT-015). After several in a row it counts as a failure.
    fn asks_again(error: Option<&LanguageServiceError>, editor: &WeakEntity<EditorView>, app: &mut App) -> bool {
        let Some(asked) = editor.upgrade() else { return false };
        let (now, service_run) = (app.background_executor().now(), asked.read(app).service_run());
        let lost = &mut app.default_global::<Self>().lost;
        let Some(LanguageServiceError::Outdated | LanguageServiceError::Unavailable { .. }) = error else {
            *lost = FailedRequests::default();
            return false;
        };
        lost.add(now, service_run);
        lost.pause(now, service_run).is_some()
    }

    /// Returns whether the last edit was less than [`QUIET_TIME`] ago or an answer of the language service in its run `service_run` was lost just now, and goes
    /// on when that is over.
    fn has_to_wait(service_run: u64, app: &mut App) -> bool {
        let executor = app.background_executor().clone();
        let now = executor.now();
        let counting = app.default_global::<Self>();
        let until_quiet = counting.last_edit.map_or(Duration::ZERO, |last_edit| QUIET_TIME.saturating_sub(now.saturating_duration_since(last_edit)));
        let left = until_quiet.max(counting.lost.pause(now, service_run).unwrap_or_default());
        if left.is_zero() {
            return false;
        }
        if app.default_global::<Self>().waiting.is_none() {
            let waiting = app.spawn(async move |task_app| {
                executor.timer(left).await;
                task_app.update(|quiet_app| {
                    quiet_app.default_global::<Self>().waiting = None;
                    Self::go_on(quiet_app);
                });
            });
            app.default_global::<Self>().waiting = Some(waiting);
        }
        true
    }

    /// Asks how often the declaration with the name at `name` in `editor` is used, shows the answer there, and goes on.
    fn ask(editor: &Entity<EditorView>, name: ByteOffset, code_state: u64, app: &mut App) {
        let asked = editor.update(app, |view, _| {
            let snapshot = view.model().map(EditorModel::snapshot)?;
            Some((snapshot.version(), view.language_document()?.count_references(&snapshot, name, COUNT_LIMIT)))
        });
        let Some((version, request)) = asked else { return };
        let weak_editor = editor.downgrade();
        let task = app.spawn(async move |task_app| {
            let answer = request.await;
            task_app.update(|answer_app| {
                answer_app.default_global::<Self>().running = None;
                if !Self::asks_again(answer.as_ref().err(), &weak_editor, answer_app) {
                    let shown = weak_editor.update(answer_app, |view, context| view.take_count((name, version), answer, code_state, context));
                    if let Err(error) = shown {
                        tracing::debug!(%error, "an editor closed before its references were counted");
                    }
                }
                Self::go_on(answer_app);
            });
        });
        app.default_global::<Self>().running = Some(RunningCount { editor: editor.downgrade(), name, _task: task });
    }

    /// Begins a new state of the code, for which nothing was counted yet.
    fn begin_state(&mut self) {
        self.code_state = self.code_state.saturating_add(1);
        self.caller_state = self.caller_state.saturating_add(1);
        self.running = None;
        self.lost = FailedRequests::default();
    }
}
