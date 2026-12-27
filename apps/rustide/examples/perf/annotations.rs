//! The mode `annotations` of the harness: the tab that shows who changed each of 100,000 lines last (GITLINK-040, GITLINK-043, GITLINK-044).

use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow, bail, ensure};
use gpui::{ScrollDelta, ScrollEvent, point, px};
use rustide_editor_view::EditorView;
use rustide_git::{
    AnnotatedCommit, AnnotatedLines, CommitPerson, GitServiceOptions, PreviousVersion, RepositoryPath, RepositoryReading,
    fixtures::{FakeAnnotationRead, FakeRepositoryReader},
};
use rustide_platform::FolderWatch;
use rustide_user_interface::{StatePart, StateRegistry, active_document};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{EDITOR_POINT, FRAME_60_HZ_MS, GitShell, SCROLL_LINES_PER_STEP, answer_next_read, open_solution_manually, percentile_99, snapshot_with_files};

/// How many lines the text has. Each has a note of its own, which is the most work.
const LINES: usize = 100_000;

/// How many commits have written them.
const COMMITS: usize = 1_000;

/// The file.
const FILE: &str = "Totals.txt";

/// How many wheel steps are scrolled.
const SCROLL_STEPS: usize = 120;

/// How many places the caret goes to.
const PLACES: usize = 120;

/// How far the virtual clock goes on at a time while the notes are awaited.
const CLOCK_STEP: Duration = Duration::from_millis(100);

/// The most steps of [`CLOCK_STEP`] that the notes may take before the harness gives up.
const CLOCK_STEPS: usize = 200;

/// What was measured.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AnnotationFigures {
    /// From going to a line somewhere in the text to its frame with the notes, the 99th percentile in milliseconds.
    pub(crate) drawing_p99: f64,
    /// How many frames were dropped while the text and its notes scrolled.
    pub(crate) dropped_frames: usize,
}

/// Opens the tab with a note beside each line, goes to lines all over the text and scrolls it.
pub(crate) fn measure_annotations() -> anyhow::Result<AnnotationFigures> {
    let folder = TempDir::new().context("creating the folder of the annotated file")?;
    let mut shell = shell_with_notes(&folder)?;
    let drawing = (0..PLACES).map(|number| go_to(&shell, number.saturating_mul(LINES / PLACES))).collect::<anyhow::Result<Vec<Duration>>>()?;
    shell.run_command("edit.go-to-line", &[("line", "1")])?;
    shell.context.run_until_parked();
    let dropped_frames = scroll(&mut shell)?;
    Ok(AnnotationFigures { drawing_p99: percentile_99(&drawing)?, dropped_frames })
}

/// Returns a shell whose active tab shows the file in `folder` with all its notes.
fn shell_with_notes(folder: &TempDir) -> anyhow::Result<GitShell> {
    let text = (0..LINES).map(|line| format!("    total {line} = first {line} + second {line};\n")).collect::<Vec<String>>().concat();
    let file = folder.path().join(FILE);
    fs::write(&file, &text).context("writing the annotated file")?;
    let reader = FakeRepositoryReader::default();
    let (watch, events, reporter) = FolderWatch::with_reporter();
    let mut shell = GitShell::new(GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events), Some(reader.clone()), reporter)?;
    open_solution_manually(&mut shell, folder.path())?;
    let snapshot = snapshot_with_files(folder.path(), Vec::new());
    let commit = snapshot.commit.clone().ok_or_else(|| anyhow!("the repository has no commit"))?;
    reader.answer_committed_file(&commit, FILE, Some(&text));
    answer_next_read(&shell, RepositoryReading::Ready(Box::new(snapshot)))?;
    shell.run_command("git.toggle-annotate", &[("path", &file.to_string_lossy())])?;
    shell.context.run_until_parked();
    let read = reader.next_annotation_read().ok_or_else(|| anyhow!("Git is not asked who changed the lines"))?;
    tell_notes(&read)?;
    // Git has ended.
    drop(read);
    for _ in 0..CLOCK_STEPS {
        shell.context.run_until_parked();
        let annotations = read_annotations(&shell);
        if annotations.get("isReading") == Some(&json!(false)) {
            ensure!(annotations.get("problem") == Some(&Value::Null), "the notes did not come: {annotations}");
            return Ok(shell);
        }
        shell.context.executor().advance_clock(CLOCK_STEP);
    }
    bail!("the notes were not there within {CLOCK_STEPS} steps of the virtual clock")
}

/// Tells for `read` that each line was written by another commit than the one above.
fn tell_notes(read: &FakeAnnotationRead) -> anyhow::Result<()> {
    let path = RepositoryPath::from_bytes(FILE.as_bytes().to_vec());
    let commits: Vec<Arc<AnnotatedCommit>> = (0..COMMITS)
        .map(|number| {
            let author = CommitPerson { name: format!("Ada Example {number}"), email: "ada@example.invalid".to_owned() };
            Arc::new(AnnotatedCommit { id: format!("{number:040x}"), author, author_date: None, summary: "a change".to_owned(), is_history_cut_off: false })
        })
        .collect();
    for (line, commit) in commits.iter().cycle().take(LINES).enumerate() {
        let previous = Some(PreviousVersion { commit: "f".repeat(40), path: path.clone() });
        let lines = AnnotatedLines { commit: Arc::clone(commit), path: path.clone(), original_first_line: line, lines: line..line.saturating_add(1), previous };
        ensure!(read.tell(Ok(lines)), "nobody listens to who changed the lines");
    }
    Ok(())
}

/// Returns the state of the notes, with the first line alone.
fn read_annotations(shell: &GitShell) -> Value {
    shell.context.read(|app| StateRegistry::read_part(app, "git.annotations", StatePart::new(Some(0), Some(1)))).unwrap_or_default()
}

/// Puts the caret into `line`, from 0, and returns how long it took to the frame. The note of the line is the one with the caret then.
fn go_to(shell: &GitShell, line: usize) -> anyhow::Result<Duration> {
    let number = line.saturating_add(1);
    let argument = number.to_string();
    let started = Instant::now();
    // The windows are drawn at the end of the update.
    shell.run_command("edit.go-to-line", &[("line", &argument)])?;
    let elapsed = started.elapsed();
    let shown = read_annotations(shell).pointer("/caretNote/firstLine").cloned();
    ensure!(shown == Some(json!(number)), "the caret is in line {number}, and its note is that of {shown:?}");
    Ok(elapsed)
}

/// Scrolls the text with the wheel and returns how many frames took longer than one at 60 Hz.
fn scroll(shell: &mut GitShell) -> anyhow::Result<usize> {
    let event = ScrollEvent {
        position: point(px(EDITOR_POINT.0), px(EDITOR_POINT.1)),
        delta: ScrollDelta::Lines(point(0.0, SCROLL_LINES_PER_STEP)),
        ..ScrollEvent::default()
    };
    let before = first_shown_line(shell)?;
    let mut dropped = 0_usize;
    for _ in 0..SCROLL_STEPS {
        let started = Instant::now();
        shell.window.simulate_event(event.clone());
        if started.elapsed().as_secs_f64() * 1_000.0 > FRAME_60_HZ_MS {
            dropped = dropped.saturating_add(1);
        }
    }
    let after = first_shown_line(shell)?;
    ensure!(after > before, "the text did not scroll from line {before}");
    Ok(dropped)
}

/// Returns the first line of the text that is in view, from 0.
fn first_shown_line(shell: &GitShell) -> anyhow::Result<usize> {
    let shown = shell.context.read(|app| Some(active_document(app)?.main_view(app).downcast::<EditorView>().ok()?.read(app).shown_lines().start));
    shown.ok_or_else(|| anyhow!("the active tab shows no text"))
}
