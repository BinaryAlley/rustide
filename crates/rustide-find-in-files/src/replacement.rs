//! Replacing every match in many files as one action (FINDFILES-051 to FINDFILES-057).

use std::{collections::HashSet, mem, sync::Arc, time::Duration};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, SharedString, WeakEntity};
use parking_lot::Mutex;
use rustide_commands::CommandOrigin;
use rustide_text_search::{ReplacementText, TextPattern};
use rustide_user_interface::{AgentPermissions, CHANGE_CLOSED_FILES, CommandDispatcher, DocumentEntry, FilesInChange, OpenFiles, OpenSolutionSaves};

use crate::{
    FindInFiles,
    files_to_search::FilesToSearch,
    path_key::PathKey,
    replacement_documents::DocumentsToReplace,
    replacement_worker::{ReplacementWork, WriteAnswer, WriteRequest, replace_in_closed_files},
    search_access::SearchAccess,
    search_run::{SearchRun, SharedSearch},
    searched_text_part::SearchedTextPart,
};

/// How long to wait before looking again whether a document has loaded.
pub(crate) const LOADING_DELAY: Duration = Duration::from_millis(10);

/// What is replaced, where, and for whom.
#[derive(Debug)]
pub(crate) struct ReplacementRequest {
    /// What is looked for.
    pub(crate) pattern: TextPattern,
    /// What takes its place.
    pub(crate) new_text: ReplacementText,
    /// The files.
    pub(crate) files: FilesToSearch,
    /// The part of the one document among them in which matches are replaced, unless that is all of it (FINDFILES-087).
    pub(crate) part: Option<SearchedTextPart>,
    /// Which of them may be read and changed.
    pub(crate) access: Arc<SearchAccess>,
    /// Whether files may be written that are not open (FINDFILES-059).
    pub(crate) may_write_closed_files: bool,
    /// Who wants it.
    pub(crate) origin: CommandOrigin,
    /// What the action is called (FINDFILES-057).
    pub(crate) description: SharedString,
}

/// Starts replacing as `request` says, after the replacement before has ended, whose `previous` is closed then. Returns the run, for whoever shows what it
/// does, and what is closed when this one has ended.
///
/// Files are read and changed on other threads, each wholly or not at all ([`ReplacementWork`]). Only the user interface thread knows which files are open,
/// so a thread asks before it writes one, and what is open is changed in the editor at the end ([`DocumentsToReplace`]). In the same moment all that was
/// changed becomes one action that can be taken back. Dropping the run, or stopping it, ends the replacement before the next file and not in the middle of
/// one, and what was changed by then becomes an action all the same.
pub(crate) fn start_replacing(
    service: WeakEntity<FindInFiles>,
    request: ReplacementRequest,
    previous: Option<Receiver<()>>,
    app: &mut App,
) -> (SearchRun, Receiver<()>) {
    let (changes, news) = async_channel::bounded(1);
    let (end, ended) = async_channel::bounded(1);
    let (ending, outcomes) = async_channel::bounded(1);
    let shared = Arc::<SharedSearch>::default();
    let run_shared = Arc::clone(&shared);
    // Rustide does not end in the middle of it.
    let under_way = DocumentEntry::saves(app).begin();
    app.spawn(async move |task_app| {
        let may_begin = if let Some(earlier) = previous {
            let _closed = earlier.recv().await;
            task_app.update(|begin_app| check_after_waiting(&request, begin_app))
        } else {
            Ok(())
        };
        let outcome = match may_begin {
            Ok(()) => replace(service, request, (shared, changes), task_app).await,
            Err(refusal) => Err(refusal),
        };
        // Nobody listens any more when something else was searched for meanwhile.
        let _is_unheard: bool = ending.send(outcome).await.is_err();
        drop::<Sender<()>>(end);
        drop(under_way);
    })
    .detach();
    let working = app.background_spawn(async move { outcomes.recv().await.unwrap_or(Ok(())) });
    (SearchRun::new(run_shared, news, working), ended)
}

/// Checks whether what `request` says may still begin after it has waited for the replacement before it (MCPOPTIONS-041).
///
/// # Errors
///
/// Returns what the agent is told that may not have it any more.
fn check_after_waiting(request: &ReplacementRequest, app: &mut App) -> Result<(), String> {
    let needs: &[_] = if request.may_write_closed_files { &[&CHANGE_CLOSED_FILES] } else { &[] };
    CommandDispatcher::run_for(app, request.origin, |origin_app| AgentPermissions::check_going_on(origin_app, needs))
}

/// Replaces as `request` says, in the closed files first and then in the open ones.
///
/// # Errors
///
/// Returns why the replacement could not begin. Then nothing was changed.
async fn replace(
    service: WeakEntity<FindInFiles>,
    request: ReplacementRequest,
    (shared, changes): (Arc<SharedSearch>, Sender<()>),
    task_app: &mut AsyncApp,
) -> Result<(), String> {
    let ReplacementRequest { pattern, new_text, files, part, access, may_write_closed_files, origin, description } = request;
    let open_files: HashSet<PathKey> = task_app.update(|app| OpenFiles::now(app).real_paths().iter().map(|path| PathKey::new(path)).collect());
    // No command runs any more, so nobody else says that what an agent replaces counts as written by it (MCPOPTIONS-061).
    let saves = task_app.update(|app| CommandDispatcher::run_for(app, origin, OpenSolutionSaves::now));
    let work = Arc::new(ReplacementWork {
        shared,
        pattern,
        new_text,
        access,
        saves,
        changes,
        may_write_closed_files,
        open_files,
        taken_files: Mutex::default(),
        documents: Mutex::default(),
        written_files: Mutex::default(),
    });
    let (requests, asked) = async_channel::unbounded();
    let executor = task_app.background_executor().clone();
    let working = task_app.background_spawn(replace_in_closed_files(Arc::clone(&work), files, requests, executor));
    while let Ok(first) = asked.recv().await {
        let mut waiting = vec![first];
        while let Ok(next) = asked.try_recv() {
            waiting.push(next);
        }
        answer(waiting, &work.shared, task_app).await;
    }
    let texts = Arc::new(working.await?);
    let files_in_editors = mem::take(&mut *work.documents.lock());
    DocumentsToReplace { service, work: Arc::clone(&work), texts, part, origin, description }.replace(files_in_editors, task_app).await;
    work.shared.progress.lock().hand_out_the_rest();
    Ok(())
}

/// Answers `requests` for writing files as soon as that is possible. When the replacement is stopped, the rest of them get no answer.
async fn answer(mut requests: Vec<WriteRequest>, shared: &SharedSearch, task_app: &mut AsyncApp) {
    while !requests.is_empty() && !shared.is_stopped() {
        match task_app.update(|app| answer_now(&mut requests, app)) {
            Some(free) => {
                let _closed = free.recv().await;
            }
            None if requests.is_empty() => {}
            None => task_app.background_executor().timer(LOADING_DELAY).await,
        }
    }
}

/// Answers those of `requests` that can be answered now. Those that stay wait until a document has loaded, or until what is returned is closed.
fn answer_now(requests: &mut Vec<WriteRequest>, app: &mut App) -> Option<Receiver<()>> {
    let open_files = OpenFiles::now(app);
    if open_files.has_unknown() {
        return None;
    }
    let held_files = FilesInChange::of(app);
    let mut busy = None;
    requests.retain(|request| {
        let answer = if open_files.of_file(&request.path).is_some() {
            WriteAnswer::Open
        } else {
            match held_files.try_hold([request.path.as_path()]) {
                Ok(hold) => WriteAnswer::Held(hold),
                Err(free) => {
                    busy = Some(free);
                    return true;
                }
            }
        };
        // The thread waits for it. If it did not, the file would be free again right away.
        let _is_gone: bool = request.answer.try_send(answer).is_err();
        false
    });
    busy
}
