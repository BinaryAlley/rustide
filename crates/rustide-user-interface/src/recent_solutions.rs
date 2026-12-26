//! The [`RecentSolutions`] type.

use std::{
    collections::VecDeque,
    mem,
    path::{Path, PathBuf, absolute},
    rc::Rc,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{App, AppContext as _, AsyncApp, BorrowAppContext as _, Entity, Global, Task};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_workspace::{RecentSolutionChange, RecentSolutionsFile};
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, ExitWork, FileAccess, Question, QuestionAnswer, QuestionKind, QuestionService, Setting, SettingsRegistry, SolutionService,
    StateRegistry, StatusMessage, closing_solution::open_solution_at, file_access::WITHHELD_TEXT, listed_item_count::ListedItemCount,
    prepared_question::PreparedQuestion, recent_solution_places::RecentSolutionPlaces, register_exit_work, register_submenu_rows, shorten_in_middle,
};

/// The label of the submenu of the File menu (RECENTSLN-001).
pub(crate) const RECENT_SOLUTIONS_MENU: &str = "Recent Projects and Solutions";

/// Opens the solution at a place of the list (RECENTSLN-007).
pub(crate) const OPEN_RECENT_SOLUTION: CommandId = CommandId::new("file.open-recent-solution");

/// The input of [`OPEN_RECENT_SOLUTION`].
const PLACE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "place",
    description: "The place in the list, as the state shell.recentSolutions gives it; 1 is the solution that was opened last.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// How many solutions are shown (RECENTSLN-003, OPTENV-020).
pub(crate) const ITEM_COUNT: Setting<ListedItemCount> = Setting {
    name: "environment.recent-item-count",
    default: ListedItemCount::DEFAULT,
    description: "How many solutions the File menu lists under Recent Projects and Solutions, from 1 to 24.",
};

/// What an agent reads in place of the name and the folder of a solution that it is not told of (RECENTSLN-013).
const OUTSIDE_SOLUTION: &str = "A solution outside the folders AI agents may use";

/// How many characters of a folder a row shows.
const FOLDER_LENGTH: f32 = 60.0;

/// How long Rustide waits for the list to be written when it exits.
const WRITING_PATIENCE: Duration = Duration::from_secs(2);

/// The answer that takes the solution off the list.
const REMOVE: QuestionAnswer = QuestionAnswer { id: "remove", permissions: &[], is_default: true, is_way_out: false };

/// The answer that leaves the list as it is.
const KEEP: QuestionAnswer = QuestionAnswer { id: "keep", permissions: &[], is_default: false, is_way_out: true };

/// What to do with a solution on the list whose file is gone (RECENTSLN-004).
const MISSING_SOLUTION: QuestionKind = QuestionKind {
    id: "solutions.remove-missing",
    description: "Whether a solution whose file no longer exists is taken off the list of recent solutions.",
    answers: &[REMOVE, KEEP],
    user_only: None,
};

/// The solutions that were open last (specs/shell/recent-solutions.md). Until [`Self::start`] is called, the list lasts as long as Rustide runs.
///
/// One task on the background executor does everything with the file, in the order it is told to. Each change shows at once, and again on top of what other
/// Rustides wrote meanwhile, as soon as it is in the file.
#[derive(Debug, Default)]
pub struct RecentSolutions {
    /// The solutions, the one opened last first; more than are shown.
    solutions: Vec<PathBuf>,
    /// The changes that are not in the file yet, in their order.
    unwritten: VecDeque<RecentSolutionChange>,
    /// What reads and writes the file, and what takes over the result. They come before `orders`, so that they are dropped before the channel closes.
    _tasks: Option<[Task<()>; 2]>,
    /// Where writes are ordered.
    orders: Option<Sender<FileOrder>>,
    /// What looks whether the file of the solution chosen last is there. Choosing another one ends it.
    opening: Option<Task<()>>,
}

impl Global for RecentSolutions {}

impl RecentSolutions {
    /// Begins to read the list in `folder` in the background, and from then on keeps it there. Without a folder it is not kept. The folder is that of the
    /// settings, which is closed to AI agents ([`SettingsRegistry::start`]).
    pub fn start(app: &mut App, folder: Option<PathBuf>) {
        let Some(folder) = folder else {
            tracing::warn!("no folder for the user's configuration is known, so the list of recent solutions is not kept");
            return;
        };
        let (orders, ordered) = async_channel::unbounded();
        let (results, done) = async_channel::unbounded();
        let file_task = app.background_spawn(keep_file(RecentSolutionsFile::new(folder), ordered, results));
        let result_task = app.spawn(async move |task_app: &mut AsyncApp| {
            while let Ok(result) = done.recv().await {
                task_app.update(|result_app| {
                    result_app.update_global::<Self, _>(|this, _| this.take(result));
                    Self::follow_places(result_app);
                });
            }
        });
        let earlier = mem::take(app.default_global::<Self>());
        app.set_global(Self { _tasks: Some([file_task, result_task]), orders: Some(orders), ..earlier });
        if let Err(error) = register_exit_work(app, ExitWork { name: "Recent solutions", limit: WRITING_PATIENCE, finish: Rc::new(Self::finish) }) {
            tracing::error!(%error, "Rustide does not wait for the list of recent solutions when it exits");
        }
    }

    /// Puts the solution at `path`, which was read, at the top (RECENTSLN-002).
    pub(crate) fn note_opened(app: &mut App, path: &Path) {
        match absolute(path) {
            Ok(full_path) if full_path.to_str().is_some() => Self::change(app, RecentSolutionChange::Opened(full_path)),
            Ok(_) => tracing::warn!("the path of the solution is no text, so it is not on the list of recent solutions"),
            Err(error) => tracing::warn!(%error, "the solution is not on the list of recent solutions"),
        }
    }

    /// Returns the rows of the submenu with the recent solutions (RECENTSLN-001, RECENTSLN-006), as whoever reads them now is told of them (RECENTSLN-013).
    pub(crate) fn menu_rows(app: &App) -> Vec<MenuItem> {
        let shown = Self::shown(app);
        if shown.is_empty() {
            return vec![MenuItem::CommandRow(MenuCommandRow::new(OPEN_RECENT_SOLUTION).with_label("(None)").available_when(false))];
        }
        let access = FileAccess::now(app);
        let rows = shown.iter().zip(1_u32..).map(|(path, place)| {
            let label = if RecentSolutionPlaces::is_told(app, path, &access) { row_label(place, path) } else { format!("{place} {OUTSIDE_SOLUTION}") };
            let row = MenuCommandRow::new(OPEN_RECENT_SOLUTION).with_argument("place", &place.to_string()).with_own_label(label);
            MenuItem::CommandRow(if let Some(digit) = char::from_digit(place, 10) { row.with_access_key(digit) } else { row })
        });
        rows.collect()
    }

    /// Returns the solutions that Rustide has seen, the one opened last first, also those beyond the ones the File menu shows (RECENTSLN-005, GITBAR-013).
    pub fn paths(app: &App) -> &[PathBuf] {
        app.try_global::<Self>().map_or(&[][..], |this| this.solutions.as_slice())
    }

    /// Registers the state with the list.
    ///
    /// # Errors
    ///
    /// Returns the identifier of the state when it is registered already.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let read = |reader_app: &App| {
            let access = FileAccess::now(reader_app);
            let rows = Self::shown(reader_app).iter().zip(1_u32..).map(|(path, place)| {
                if RecentSolutionPlaces::is_told(reader_app, path, &access) {
                    json!({ "place": place, "path": path.to_string_lossy() })
                } else {
                    json!({ "place": place, "withheld": WITHHELD_TEXT })
                }
            });
            Value::Array(rows.collect())
        };
        let description = "The solutions that were open last, as the File menu lists them, the last one first: each with its place, which file.open-recent-solution takes, and its path, or withheld with the reason in place of the path of one outside the folders AI agents may use.";
        StateRegistry::register(app, "shell.recentSolutions", description, Rc::new(read))
    }

    /// Returns the solutions that are shown, the one opened last first.
    fn shown(app: &App) -> &[PathBuf] {
        let solutions = app.try_global::<Self>().map_or(&[][..], |this| &this.solutions);
        solutions.get(..SettingsRegistry::get(app, &ITEM_COUNT).get()).unwrap_or(solutions)
    }

    /// Makes `change` in the list, and in the background in the file. What observes the list hears of it (GITBAR-013).
    fn change(app: &mut App, change: RecentSolutionChange) {
        match &change {
            RecentSolutionChange::Opened(path) | RecentSolutionChange::Removed(path) => RecentSolutionPlaces::forget(app, path),
        }
        app.update_default_global::<Self, _>(|this, _| {
            change.apply(&mut this.solutions);
            if let Some(orders) = &this.orders {
                match orders.try_send(FileOrder::Change(change.clone())) {
                    Ok(()) => this.unwritten.push_back(change),
                    Err(error) => tracing::warn!(%error, "the list of recent solutions is not written any more"),
                }
            }
        });
    }

    /// Finds out in the background where the solutions of the list lead, as far as nobody knows (RECENTSLN-013). This happens when the file with the list was
    /// read or written, and for a list that is not kept when a solution has loaded or closes, so that it takes nothing from the start of a load.
    pub(crate) fn follow_places(app: &mut App) {
        let paths = Self::paths(app).to_vec();
        RecentSolutionPlaces::follow(app, &paths);
    }

    /// Takes over `result`, with the changes that are not in the file yet on top.
    fn take(&mut self, result: FileResult) {
        if result.is_of_change {
            self.unwritten.pop_front();
        }
        if let Some(mut solutions) = result.solutions {
            for change in &self.unwritten {
                change.apply(&mut solutions);
            }
            self.solutions = solutions;
        }
    }

    /// Returns what ends when every change so far was written.
    fn finish(app: &mut App) -> Task<Result<(), String>> {
        let (done, written) = oneshot::channel();
        let orders = app.default_global::<Self>().orders.clone();
        app.background_spawn(async move {
            let stopped = || "the list of recent solutions is not written any more".to_owned();
            let Some(orders) = orders else { return Ok(()) };
            orders.send(FileOrder::Tell(done)).await.map_err(|_| stopped())?;
            written.await.map_err(|_| stopped())
        })
    }

    /// Opens the solution at the place that `arguments` name in `solution`, once the disk has said that its file is there (RECENTSLN-004).
    fn open(solution: &Entity<SolutionService>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let named = arguments.get("place").unwrap_or_default().trim();
        let index = named.parse::<usize>().ok().and_then(|place| place.checked_sub(1));
        let path =
            index.and_then(|index| Self::shown(app).get(index)).cloned().ok_or_else(|| format!("The list of recent solutions has no place \"{named}\"."))?;
        let access = FileAccess::now(app);
        access.check(&path, None)?;
        let origin = CommandDispatcher::origin(app);
        let (wanted, checked_path) = (solution.clone(), path.clone());
        // An agent learns of a file that it may not use only that it may not use it, which opening it says.
        let check = app.background_spawn(async move { access.check_on_disk(&checked_path).is_ok() && matches!(checked_path.try_exists(), Ok(false)) });
        let opening = app.spawn(async move |task_app: &mut AsyncApp| {
            let is_gone = check.await;
            task_app.update(|found_app| {
                CommandDispatcher::run_for(found_app, origin, |origin_app| {
                    let outcome = if is_gone { offer_to_remove(path, origin_app) } else { open_solution_at(&wanted, path, origin_app) };
                    if let Err(message) = outcome {
                        StatusMessage::set(origin_app, message);
                    }
                });
            });
        });
        app.default_global::<Self>().opening = Some(opening);
        Ok(())
    }
}

/// What the task with the file is told to do.
#[derive(Debug)]
enum FileOrder {
    /// Make this change in the file.
    Change(RecentSolutionChange),
    /// Say when everything before this is done.
    Tell(oneshot::Sender<()>),
}

/// What came of reading the file or of a change in it.
#[derive(Debug)]
struct FileResult {
    /// Whether it was a change.
    is_of_change: bool,
    /// What the file holds now, or `None` when that failed.
    solutions: Option<Vec<PathBuf>>,
}

/// Registers the command, the setting and the question about a solution that is gone.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_recent_solutions(app: &mut App, solution: &Entity<SolutionService>, access: AgentAccess) -> Result<(), CommandError> {
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &ITEM_COUNT).map_err(duplicate)?;
    QuestionService::register(app, MISSING_SOLUTION).map_err(|_| duplicate(MISSING_SOLUTION.id))?;
    let opened_in = solution.clone();
    let command = Command::new(OPEN_RECENT_SOLUTION, "Open Recent Solution").with_parameters(PLACE_PARAMETERS).with_agent_access(access);
    register_submenu_rows(app, RECENT_SOLUTIONS_MENU, Rc::new(RecentSolutions::menu_rows))
        .map_err(|_| CommandError::DuplicateId { id: OPEN_RECENT_SOLUTION })?;
    CommandDispatcher::register(app, command, Some(Rc::new(move |arguments, run_app| RecentSolutions::open(&opened_in, arguments, run_app))))
}

/// Reads `file`, then does what is `ordered`, and tells what came of each in `results`.
async fn keep_file(file: RecentSolutionsFile, ordered: Receiver<FileOrder>, results: Sender<FileResult>) {
    let mut outcome = Some((false, file.read()));
    loop {
        if let Some((is_of_change, read)) = outcome.take() {
            let solutions = read.inspect_err(|error| tracing::warn!(%error, "the list of recent solutions is not up to date")).ok();
            if results.send(FileResult { is_of_change, solutions }).await.is_err() {
                return;
            }
        }
        let Ok(order) = ordered.recv().await else { return };
        match order {
            FileOrder::Change(change) => outcome = Some((true, file.change(&change))),
            FileOrder::Tell(done) => {
                if done.send(()).is_err() {
                    tracing::debug!("nobody waits for the list of recent solutions any more");
                }
            }
        }
    }
}

/// Says that the file at `path` is gone, and takes it off the list when the answer says so.
///
/// # Errors
///
/// Returns why nothing can be asked now.
fn offer_to_remove(path: PathBuf, app: &mut App) -> Result<(), String> {
    let text = format!("{} no longer exists. Take it off the list of recent solutions?", path.display());
    let told =
        RecentSolutionPlaces::text_about(app, &path, text.clone(), format!("{OUTSIDE_SOLUTION} no longer exists. Take it off the list of recent solutions?"));
    let question = Question {
        kind: MISSING_SOLUTION.id,
        origin: CommandDispatcher::origin(app),
        title: "Solution Not Found".into(),
        text: text.into(),
        items: Vec::new(),
        note: None,
        labels: vec![(REMOVE.id, "Remove".into()), (KEEP.id, "Keep".into())],
    };
    let answered = move |answer: &'static str, answer_app: &mut App| {
        if answer == REMOVE.id {
            RecentSolutions::change(answer_app, RecentSolutionChange::Removed(path));
        }
    };
    QuestionService::ask_prepared(app, PreparedQuestion::new(question, answered).with_text_by_reader(told)).map(drop).map_err(|error| error.to_string())
}

/// Returns the label of the row at `place` for the solution at `path`: its place, its name and its folder, which loses its middle when it is long.
fn row_label(place: u32, path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(path).to_string_lossy();
    let count = |text: &str| u16::try_from(text.chars().count()).map_or(f32::MAX, f32::from);
    format!("{place} {name} ({})", shorten_in_middle(&folder, FOLDER_LENGTH, count))
}
