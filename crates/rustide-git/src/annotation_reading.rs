//! What happens in the background until the notes beside a file's lines are there: both texts are read and compared, and what Git tells is made into parts for
//! the user interface (GITLINK-040, GITLINK-042, GITLINK-044).

use std::{
    fs,
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::{Duration, SystemTime},
};

use async_channel::Sender;
use gpui::{BackgroundExecutor, SharedString};
use rustide_editor_view::{MAXIMUM_COMPARED_BYTES, MarginNote};
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineEnding, TextEncoding, TextSnapshot, TextVersion};
use rustide_user_interface::{FileAccess, local_time_text};
use rustide_workspace::{TextFile, TextFileError};

use crate::{
    AnnotatedCommit, RepositoryPath, RepositoryReader, RunningAnnotationRead, StoredText,
    annotation_block::AnnotatedRepository,
    annotations::{AnnotationBlock, Annotations, ArrivingAnnotations},
    changes_model::shown_on_one_line,
    changes_window::short_id,
    compare_commands::may_read,
    reading_guard::ReadingGuard,
};

/// How long the user interface has the notes that are there before it gets more of them.
const PART_DELAY: Duration = Duration::from_millis(100);

/// What stands beside lines that are not committed (GITLINK-042).
static NOT_COMMITTED: LazyLock<SharedString> = LazyLock::new(|| "Not committed".into());

/// What is said of a file above the limit.
const TOO_LARGE: &str = "The file is too large to tell who changed its lines.";

/// The text that gets the notes.
#[derive(Debug, Clone)]
pub(crate) enum ShownText {
    /// This one, of an open document or of the tab that is there already.
    Open(TextSnapshot),
    /// The one that the file has on the disk.
    OnDisk,
    /// The one that the commit has (GITLINK-043).
    Stored,
}

/// What it takes to read the texts, worked out on the user interface thread.
pub(crate) struct AnnotationReading {
    /// What reads the repository.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in it.
    pub(crate) guard: Arc<ReadingGuard>,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit whose version gets the notes from Git. For [`ShownText::Stored`] it is as somebody has named it.
    pub(crate) commit: String,
    /// The path of the file in it.
    pub(crate) committed_place: RepositoryPath,
    /// The file.
    pub(crate) file: PathBuf,
    /// How the encoding of the file is found.
    pub(crate) detection: EncodingDetection,
    /// The text that gets the notes.
    pub(crate) shown: ShownText,
    /// What the one may do who wants it.
    pub(crate) access: FileAccess,
}

/// Both texts, once they are read and compared.
pub(crate) struct ReadTexts {
    /// The whole id of the commit.
    pub(crate) commit: String,
    /// The text that gets the notes.
    pub(crate) shown: TextFile,
    /// The one that the commit has.
    pub(crate) stored: StoredText,
    /// The notes, of which none has come yet.
    pub(crate) arriving: ArrivingAnnotations,
    /// Where the path of the file leads.
    pub(crate) destination: PathDestination,
}

/// The notes that are there by now.
pub(crate) struct ToldNotes {
    /// What is known of each line.
    pub(crate) annotations: Arc<Annotations>,
    /// The same for the margin.
    pub(crate) notes: Arc<[MarginNote]>,
    /// How it ended, when no more will come: well, or why some lines have no notes.
    pub(crate) ending: Option<Result<(), String>>,
}

impl AnnotationReading {
    /// Returns the repository that is read, for whoever goes on asking it.
    pub(crate) fn repository(&self) -> AnnotatedRepository {
        AnnotatedRepository { reader: Arc::clone(&self.reader), guard: Arc::clone(&self.guard), top_folder: self.top_folder.clone(), detection: self.detection }
    }

    /// Reads both texts and compares them. Blocks, so it is called on a background thread (AGENTS.md rule 24). An agent's file is followed first.
    ///
    /// # Errors
    ///
    /// Returns in a sentence why nobody can tell who changed the lines. It goes to the message bar, which agents can read, so it names no file.
    pub(crate) fn read(&self) -> Result<ReadTexts, String> {
        let destination = self.access.follow(&self.file)?;
        may_read(&self.guard, &self.top_folder)?;
        let commit = if matches!(self.shown, ShownText::Stored) { self.find_version()? } else { self.commit.clone() };
        let stored = self.reader.read_stored_text(&self.top_folder, &commit, &self.committed_place, self.detection, MAXIMUM_COMPARED_BYTES)?;
        let shown = self.read_shown(&stored)?;
        let arriving = ArrivingAnnotations::new(&stored, &TextSnapshot::new(&shown.text, TextVersion::default()));
        Ok(ReadTexts { commit, shown, stored, arriving, destination })
    }

    /// Returns the whole id of the commit that somebody has named.
    fn find_version(&self) -> Result<String, String> {
        let commit = self.reader.find_commit(&self.top_folder, &self.commit)?.id;
        if matches!(self.reader.read_version_id(&self.top_folder, &commit, &self.committed_place), Ok(None)) {
            return Err("This commit does not have this file, so there are no lines to put notes beside.".to_owned());
        }
        Ok(commit)
    }

    /// Returns the text that gets the notes, for the commit's text `stored`.
    fn read_shown(&self, stored: &StoredText) -> Result<TextFile, String> {
        let unreadable = |reason: String| format!("The file cannot be shown with notes: {reason}");
        let with_text = |text: String| {
            let line_ending = LineEnding::detect(&text);
            TextFile { text, encoding: TextEncoding::Utf8, line_ending }
        };
        match &self.shown {
            ShownText::Open(snapshot) => Ok(with_text(snapshot.to_text())),
            ShownText::Stored => Ok(with_text(stored.text.clone())),
            ShownText::OnDisk => {
                let size = fs::metadata(&self.file).map_err(|error| unreadable(error.kind().to_string()))?.len();
                if usize::try_from(size).is_ok_and(|bytes| bytes <= MAXIMUM_COMPARED_BYTES) {
                    TextFile::read_marked(&self.file, self.detection).map(|(file, _)| file).map_err(|error: TextFileError| unreadable(error.reason()))
                } else {
                    Err(TOO_LARGE.to_owned())
                }
            }
        }
    }
}

/// Takes in what `running` finds and sends to `told` what is known by then: at once when the first lines are there, and from then on every [`PART_DELAY`] while
/// there is more. The last one says how it ended. It ends early when nobody listens.
pub(crate) async fn tell_notes(mut arriving: ArrivingAnnotations, running: RunningAnnotationRead, executor: BackgroundExecutor, told: Sender<ToldNotes>) {
    let mut problem = None;
    loop {
        let mut next = running.found.recv().await.ok();
        while let Some(part) = next {
            match part {
                Ok(lines) => arriving.take(lines),
                Err(reason) => problem = Some(reason),
            }
            next = running.found.try_recv().ok();
        }
        // Everything that came was taken, so nothing follows once Git has let go of its end.
        let has_ended = running.found.is_closed() && running.found.is_empty();
        let annotations = arriving.to_annotations();
        let notes = margin_notes(&annotations);
        let ending = has_ended.then(|| match problem.take() {
            Some(reason) => Err(reason),
            None if arriving.is_complete() => Ok(()),
            None => Err("Git ended before it had told who changed every line.".to_owned()),
        });
        if told.send(ToldNotes { annotations: Arc::new(annotations), notes, ending }).await.is_err() || has_ended {
            return;
        }
        executor.timer(PART_DELAY).await;
    }
}

/// Returns what the margin says of `annotations`.
fn margin_notes(annotations: &Annotations) -> Arc<[MarginNote]> {
    let note = |block: &AnnotationBlock| match &block.commit {
        Some(commit) => MarginNote {
            lines: block.lines.clone(),
            link: short_id(&commit.id).into(),
            text: shown_on_one_line(&commit.author.name).into(),
            end: shown_date(commit).into(),
        },
        None => MarginNote { lines: block.lines.clone(), link: SharedString::default(), text: NOT_COMMITTED.clone(), end: SharedString::default() },
    };
    annotations.blocks().iter().map(note).collect()
}

/// Returns the day of `commit`, with a sign when the lines can be older because the history on this computer begins there.
fn shown_date(commit: &AnnotatedCommit) -> String {
    let day = commit.author_date.and_then(day_of).unwrap_or_default();
    if commit.is_history_cut_off { format!("\u{2264} {day}") } else { day }
}

/// Returns the day that `time` is on in the computer's time zone.
fn day_of(time: SystemTime) -> Option<String> {
    let text = local_time_text(time)?;
    text.split(' ').next().map(str::to_owned)
}

#[cfg(test)]
#[path = "../tests/unit/annotation_reading.rs"]
mod tests;
