//! The [`VersionChoices`] type: asking the user which of two versions of a file is kept (FILECMD-043).

use std::{
    io, mem,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, AsyncApp, Global, SharedString};
use rustide_commands::CommandOrigin;
use rustide_platform::{ChoiceOutcome, FileVersion, PathDestination, RecycleBin, SaveRecovery, SavedVersion, TwoVersions, is_same_path};
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};
use rustide_workspace::RecoveredSave;

use crate::{
    ComparedContent, ComparedVersion, ExitWork, FilesInChange, LanguageHost, OpenFiles, PreparedQuestion, Question, QuestionAnswer, QuestionKind,
    QuestionService, RecycleBinInUse, RegistrationError, StatusMessage, SystemEncoding, UnfinishedSaves, VersionComparison, WorkInProgress,
    loading_from_disk::load_from_disk, register_exit_work,
};

/// The answer that keeps the file as it is.
const KEEP_FILE: &str = "keep-file";

/// The answer that makes the text of the save the file.
const USE_SAVED: &str = "use-saved-text";

/// The answer that leaves both versions where they are.
const DECIDE_LATER: &str = "decide-later";

/// An answer that is neither the default nor the way out.
const PLAIN: QuestionAnswer = QuestionAnswer { id: KEEP_FILE, permissions: &[], is_default: false, is_way_out: false };

/// The question which of two versions of a file is kept.
const CHOOSE_VERSION: QuestionKind = QuestionKind {
    id: "files.choose-version",
    description: "Which version of a file is kept: the file as it is, or the text of a save that was interrupted.",
    answers: &[PLAIN, QuestionAnswer { id: USE_SAVED, ..PLAIN }, QuestionAnswer { id: DECIDE_LATER, is_default: true, is_way_out: true, ..PLAIN }],
    user_only: Some("Only the user can decide which version of a file is kept, because the other one is given up."),
};

/// How long it counts as true what was found out about two versions. When the question has to wait longer, they are read again.
const FRESH_FOR: Duration = Duration::from_secs(5);

/// How long Rustide waits with its exit until a version that was chosen is the file.
const CHOOSING_PATIENCE: Duration = Duration::from_secs(10);

/// The files with two versions between which the user has to choose, because a save was cut off and something else has changed the file since.
///
/// Each gets a question of its own, one after another, when the user can notice it ([`QuestionService::ask_when_quiet`]). Right before, and once more when it
/// is answered, both versions are read again, so nobody decides about something that is not true any more (QUESTION-022). Whoever decides later is asked again
/// when the solution is opened the next time.
#[derive(Debug, Default)]
pub(crate) struct VersionChoices {
    /// The saves that nobody has decided about yet, in the order in which they are asked about.
    undecided: Vec<RecoveredSave>,
    /// The saves that the user decides about later, or that could not be carried out.
    put_off: Vec<RecoveredSave>,
    /// How many files of this round are done, which the number of the next one follows from.
    done_count: usize,
    /// Goes up when the files are forgotten, so that what was begun before is not taken for one of the new solution.
    round: usize,
    /// What happens with the first of them now.
    stage: ChoiceStage,
    /// The choices that are being carried out, for which Rustide waits before it ends.
    work: WorkInProgress,
}

impl Global for VersionChoices {}

/// What happens with the first file that nobody has decided about. One thing happens at a time.
#[derive(Debug, Default)]
enum ChoiceStage {
    /// Nothing.
    #[default]
    Idle,
    /// Its versions are being read.
    Examining,
    /// Its question waits for a moment in which the user can notice it.
    Waiting(Box<ExaminedSave>),
    /// Its question is open.
    Asking,
    /// The choice is being carried out.
    Choosing,
}

/// Two versions of a file as they are right before the user is asked.
#[derive(Debug)]
struct ExaminedSave {
    /// The versions.
    versions: TwoVersions,
    /// The file as it is.
    current: ComparedVersion,
    /// The text that was being saved.
    new: ComparedVersion,
    /// Whether there is a recycle bin for the one that is not chosen.
    has_bin: bool,
    /// When all this was found out.
    read_at: Instant,
}

impl VersionChoices {
    /// Registers the question, and lets Rustide wait for choices that are being carried out before it ends.
    ///
    /// # Errors
    ///
    /// Returns an error when one of them is already registered.
    pub(crate) fn register(app: &mut App) -> Result<(), RegistrationError> {
        QuestionService::register(app, CHOOSE_VERSION)?;
        let work = app.default_global::<Self>().work.clone();
        let finish = Rc::new(move |finish_app: &mut App| {
            let choices = work.clone();
            finish_app.background_spawn(async move {
                choices.finished().await;
                Ok(())
            })
        });
        register_exit_work(app, ExitWork { name: "Choices between versions", limit: CHOOSING_PATIENCE, finish })
    }

    /// Takes note of `save`, between whose two versions the user has to choose, and asks at a quiet moment. One that the user has put off is not asked again.
    pub(crate) fn add(app: &mut App, save: &RecoveredSave) {
        let this = app.default_global::<Self>();
        if this.put_off.iter().chain(&this.undecided).any(|known| is_same_save(known, save)) {
            return;
        }
        this.undecided.push(save.clone());
        Self::go_on(app);
    }

    /// Forgets every file, as closing the solution does, and takes the open question back. Nothing changes on the disk.
    pub(crate) fn clear(app: &mut App) {
        let Some(this) = app.has_global::<Self>().then(|| app.global_mut::<Self>()) else { return };
        *this = Self { round: this.round.wrapping_add(1), work: this.work.clone(), ..Self::default() };
        if let Some(open) = QuestionService::open(app).filter(|open| open.kind.id == CHOOSE_VERSION.id) {
            QuestionService::withdraw(app, open.id);
        }
    }

    /// Waits for a moment to ask about the first file that nobody has decided about, unless something is under way already.
    fn go_on(app: &mut App) {
        let this = app.default_global::<Self>();
        if !matches!(this.stage, ChoiceStage::Idle) {
            return;
        }
        if this.undecided.is_empty() {
            this.done_count = 0;
        } else {
            Self::ask_when_quiet(app);
        }
    }

    /// Lets [`Self::prepare`] be called when the user can notice a question.
    fn ask_when_quiet(app: &mut App) {
        if let Err(error) = QuestionService::ask_when_quiet(app, CHOOSE_VERSION.id, Self::prepare) {
            tracing::debug!(%error, "nobody can be asked about two versions of a file");
        }
    }

    /// Reads both versions of the first file that nobody has decided about in the background.
    fn examine_first(app: &mut App) {
        let (bin, detection) = (RecycleBinInUse::of(app), SystemEncoding::detection(app));
        let this = app.default_global::<Self>();
        let Some(save) = this.undecided.first().cloned() else { return };
        this.stage = ChoiceStage::Examining;
        let round = this.round;
        let examining = app.background_spawn(async move { examine(save, &bin, detection) });
        app.spawn(async move |later_app| {
            let found = examining.await;
            later_app.update(|update_app| Self::take_examined(update_app, round, found));
        })
        .detach();
    }

    /// Takes what was found out about the first file, and waits for a moment to ask. A save that is finished by now needs no question.
    fn take_examined(app: &mut App, round: usize, found: Result<Box<ExaminedSave>, Box<RecoveredSave>>) {
        let this = app.default_global::<Self>();
        if this.round != round {
            return;
        }
        match found {
            Ok(examined) => {
                this.stage = ChoiceStage::Waiting(examined);
                Self::ask_when_quiet(app);
            }
            Err(save) => {
                this.stage = ChoiceStage::Idle;
                this.undecided.retain(|known| !is_same_save(known, &save));
                UnfinishedSaves::report(app, RecoveredSave::clone(&save));
                if matches!(save.recovery, SaveRecovery::Finished) {
                    show_in_document(save.target, app);
                }
                Self::go_on(app);
            }
        }
    }

    /// Returns the question about the first file, or `None` when there is none any more. When its versions were not read just now, that begins, and the
    /// question comes at the next quiet moment.
    fn prepare(app: &mut App) -> Option<PreparedQuestion> {
        let this = app.default_global::<Self>();
        let examined = match mem::take(&mut this.stage) {
            ChoiceStage::Waiting(examined) if examined.read_at.elapsed() < FRESH_FOR => examined,
            ChoiceStage::Waiting(_) | ChoiceStage::Idle => {
                Self::examine_first(app);
                return None;
            }
            busy @ (ChoiceStage::Examining | ChoiceStage::Asking | ChoiceStage::Choosing) => {
                this.stage = busy;
                return None;
            }
        };
        this.stage = ChoiceStage::Asking;
        let number = this.done_count.saturating_add(1);
        let count = this.done_count.saturating_add(this.undecided.len());
        let round = this.round;
        let ExaminedSave { versions, current, new, has_bin, .. } = *examined;
        let question = question_about(&versions, has_bin);
        let comparison = VersionComparison { path: versions.target().to_path_buf(), number, count, left: current, right: new };
        let answered = move |answer: &'static str, answer_app: &mut App| Self::take_answer(answer_app, round, versions, answer);
        Some(PreparedQuestion::new(question, answered).with_comparison(comparison))
    }

    /// Does what the user has decided about the first file.
    fn take_answer(app: &mut App, round: usize, versions: TwoVersions, answer: &str) {
        let this = app.default_global::<Self>();
        if this.round != round {
            return;
        }
        this.stage = ChoiceStage::Idle;
        let version = match answer {
            KEEP_FILE => SavedVersion::Current,
            USE_SAVED => SavedVersion::New,
            _ => {
                Self::finish_first(app, true);
                return;
            }
        };
        this.stage = ChoiceStage::Choosing;
        let guard = this.work.begin();
        let (files, bin) = (FilesInChange::of(app), RecycleBinInUse::of(app));
        app.spawn(async move |choosing_app| {
            let outcome = carry_out(&versions, version, &files, bin, choosing_app).await;
            drop(guard);
            choosing_app.update(|update_app| Self::take_outcome(update_app, round, &versions, version, outcome));
        })
        .detach();
    }

    /// Tells what came of a choice, shows the file in its document, and goes on with the next file.
    fn take_outcome(app: &mut App, round: usize, versions: &TwoVersions, version: SavedVersion, outcome: io::Result<ChoiceOutcome>) {
        let is_of_this_round = app.default_global::<Self>().round == round;
        if is_of_this_round {
            app.default_global::<Self>().stage = ChoiceStage::Idle;
        }
        let file = versions.target().display();
        match outcome {
            Ok(ChoiceOutcome::Outdated) => {}
            Ok(done) => {
                let line = format!("{file}: {}", outcome_text(version, &done));
                UnfinishedSaves::decide(app, versions, &line);
                if version == SavedVersion::New {
                    LanguageHost::tell_of_changed_files(app, vec![versions.target().to_path_buf()]);
                }
                show_in_document(versions.target().to_path_buf(), app);
                if is_of_this_round {
                    Self::finish_first(app, false);
                }
            }
            Err(error) => {
                let line = format!("{file}: the version that you chose could not be taken: {error}. Both versions are still there.");
                UnfinishedSaves::tell(app, &line);
                StatusMessage::set(app, line);
                if is_of_this_round {
                    Self::finish_first(app, true);
                }
            }
        }
        if is_of_this_round {
            Self::go_on(app);
        }
    }

    /// Is done with the first file in this round, and goes on with the next one.
    fn finish_first(app: &mut App, is_put_off: bool) {
        let this = app.default_global::<Self>();
        if !this.undecided.is_empty() {
            let save = this.undecided.remove(0);
            this.done_count = this.done_count.saturating_add(1);
            if is_put_off {
                this.put_off.push(save);
            }
        }
        Self::go_on(app);
    }
}

/// Returns whether `first` and `second` are the same save of the same file.
fn is_same_save(first: &RecoveredSave, second: &RecoveredSave) -> bool {
    is_same_path(&first.temporary_path, &second.temporary_path) && is_same_path(&first.target, &second.target)
}

/// Reads both versions of the file of `save` again, whose encoding `detection` finds, and finds out whether `bin` is there for it. This takes time.
///
/// # Errors
///
/// Returns what became of the save when there is nothing to choose any more.
fn examine(save: RecoveredSave, bin: &RecycleBin, detection: EncodingDetection) -> Result<Box<ExaminedSave>, Box<RecoveredSave>> {
    let recovery = if let SaveRecovery::Changed(versions) = &save.recovery { versions.look_again() } else { save.recovery.clone() };
    let SaveRecovery::Changed(versions) = recovery else { return Err(Box::new(RecoveredSave { recovery, ..save })) };
    let has_bin = bin.serves(versions.target()).unwrap_or_else(|error| {
        tracing::debug!(%error, "nobody can tell whether there is a recycle bin for a file");
        false
    });
    let compared = |heading, which| compared_version(heading, versions.target(), versions.version(which), detection);
    let current = compared("The file as it is now", SavedVersion::Current);
    let new = compared("The text that was being saved", SavedVersion::New);
    Ok(Box::new(ExaminedSave { versions, current, new, has_bin, read_at: Instant::now() }))
}

/// Returns `version` of the file at `path`, whose encoding `detection` finds, as it is compared, under `heading`.
fn compared_version(heading: &'static str, path: &Path, version: &FileVersion, detection: EncodingDetection) -> ComparedVersion {
    let bytes = version.content();
    let content = match detection.decode_file(path, bytes) {
        Ok(decoded) => ComparedContent::Text { text: TextSnapshot::new(&decoded.text, TextVersion::default()), encoding: decoded.encoding },
        Err(error) => ComparedContent::NotShown { reason: format!("This version cannot be shown as text: {error}.").into() },
    };
    ComparedVersion { heading: heading.into(), modified: version.modified(), size: u64::try_from(bytes.len()).unwrap_or(u64::MAX), content }
}

/// Returns the question which of `versions` is kept. `has_bin` says whether there is a recycle bin for the other one.
fn question_about(versions: &TwoVersions, has_bin: bool) -> Question {
    let path = versions.target();
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    let bin = RecycleBin::name();
    let note = if has_bin {
        format!("The version that you do not choose goes to the {bin}.")
    } else {
        format!(
            "There is no {bin} for this file. The version that you do not choose stays on the disk under a temporary name, which the output \"Files\" tells."
        )
    };
    Question {
        kind: CHOOSE_VERSION.id,
        origin: CommandOrigin::Rustide,
        title: "Unfinished Save".into(),
        text: format!("{name} was being saved when Rustide was interrupted, and the file has been changed since. Which version do you want to keep?").into(),
        items: Vec::new(),
        note: Some(note.into()),
        labels: vec![
            (KEEP_FILE, SharedString::from("Keep the File as It Is")),
            (USE_SAVED, "Use the Text That Was Being Saved".into()),
            (DECIDE_LATER, "Decide Later".into()),
        ],
    }
}

/// Makes `version` the file once nobody else is changing that, and gives the other one to `bin`. Returns what came of it.
async fn carry_out(versions: &TwoVersions, version: SavedVersion, files: &FilesInChange, bin: RecycleBin, app: &AsyncApp) -> io::Result<ChoiceOutcome> {
    let target = versions.target().to_path_buf();
    let destination = app.background_spawn(async move { PathDestination::of(&target) }).await;
    let path = destination.path().unwrap_or_else(|| versions.target()).to_path_buf();
    let hold = loop {
        match files.try_hold([path.as_path()]) {
            Ok(hold) => break hold,
            Err(free) => {
                let _closed = free.recv().await;
            }
        }
    };
    let chosen = versions.clone();
    let choosing = app.background_spawn(async move {
        let _hold = hold;
        chosen.choose(version, |other| bin.take(other).map(drop).map_err(io::Error::other))
    });
    choosing.await
}

/// Returns what the output says about a choice for `version` that was carried out as `outcome` says.
fn outcome_text(version: SavedVersion, outcome: &ChoiceOutcome) -> String {
    let (chosen, other) = match version {
        SavedVersion::Current => ("You kept the file as it was", "The text that was being saved"),
        SavedVersion::New => ("It has the text that was being saved now, as you chose", "The version that it had before"),
    };
    let bin = RecycleBin::name();
    match outcome {
        ChoiceOutcome::Discarded => format!("{chosen}. {other} is in the {bin}."),
        ChoiceOutcome::Kept { path } => format!("{chosen}. {other} could not be put into the {bin} and is in {}.", path.display()),
        ChoiceOutcome::Outdated => "Nothing was done, because the file has changed meanwhile.".to_owned(),
    }
}

/// Puts the text that the file at `path` has now into its document, if it is open. One with unsaved edits stays as it is.
fn show_in_document(path: PathBuf, app: &App) {
    let file = path.clone();
    let following = app.background_spawn(async move { PathDestination::of(&file) });
    app.spawn(async move |later_app| {
        let destination = following.await;
        let loading = later_app.update(|update_app| {
            let document = OpenFiles::now(update_app).of_file(destination.path()?).cloned()?;
            Some(load_from_disk(document, update_app))
        });
        let Some(loading) = loading else { return };
        if let Err(error) = loading.await {
            let message = format!("{} could not be loaded again: {error}", path.display());
            later_app.update(|update_app| StatusMessage::set(update_app, message));
        }
    })
    .detach();
}
