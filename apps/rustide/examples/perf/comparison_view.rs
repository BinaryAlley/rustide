//! The mode `comparison-view` of the harness: the tab with two texts of 100,000 lines beside each other (COMPARE-110).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow, bail, ensure};
use gpui::{Entity, Keystroke, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::CommandArguments;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{ComparedSide, TextEncoding};
use rustide_workspace::TextFile;
use tempfile::TempDir;

use crate::{EditorShell, FRAME_60_HZ_MS, SCROLL_LINES_PER_STEP, comparison::compared_texts, percentile_99, pick_positions};

/// How often the comparison is opened. The slowest time counts.
const OPENINGS: usize = 5;

/// How many keys are typed, each on another line.
const KEYS: usize = 120;

/// How many edits wait for their new differences. The slowest one counts.
const EDITS: usize = 5;

/// How many steps are scrolled.
const SCROLL_STEPS: usize = 120;

/// How often the next difference is gone to, and how often the mode changes. The slowest time counts.
const MOVES: usize = 60;

/// The modes that a comparison changes between, by their names in the command.
const MODES: [&str; 4] = ["inline", "leftOnly", "rightOnly", "sideBySide"];

/// How many lines the texts have of which the last difference is undone.
const UNDONE_LINES: usize = 100_000;

/// How far the virtual clock goes on at a time while the differences are awaited.
const CLOCK_STEP: Duration = Duration::from_millis(5);

/// The most steps of [`CLOCK_STEP`] that new differences may take before the harness gives up.
const CLOCK_STEPS: usize = 2_000;

/// A point in the text at the right.
const RIGHT_TEXT_POINT: (f32, f32) = (1_300.0, 500.0);

/// What was measured.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComparisonViewFigures {
    /// From the command to both texts on the screen, in milliseconds.
    pub(crate) open: f64,
    /// From the end of an edit to the new differences on the screen, in milliseconds, with the pause that they wait for.
    pub(crate) new_differences: f64,
    /// Typing in the right text, the 99th percentile in milliseconds.
    pub(crate) typing_p99: f64,
    /// How many frames were dropped while both texts scrolled together.
    pub(crate) dropped_frames: usize,
    /// Going to the next difference, to the painted frame, in milliseconds.
    pub(crate) next_difference: f64,
    /// Changing the mode, to the painted frame, in milliseconds.
    pub(crate) mode_change: f64,
    /// Undoing the last difference of two texts with other line breaks, to the painted frame, in milliseconds.
    pub(crate) undo_last: f64,
}

/// Opens the comparison of two texts of 100,000 lines with 1,000 differences, types in it and scrolls it.
pub(crate) fn measure_comparison_view() -> anyhow::Result<ComparisonViewFigures> {
    let folder = TempDir::new().context("creating the folder of the compared file")?;
    let (earlier, now) = compared_texts()?;
    let file = folder.path().join("Totals.cs");
    fs::write(&file, &now).context("writing the compared file")?;
    let open = measure_opening(&file, &earlier)?;
    let (mut shell, comparison) = shell_with_comparison(&file, &earlier)?;
    let next_difference = slowest_command(&shell, "comparison.next-difference", |_| Vec::new())?;
    ensure!(shell.context.read(|app| comparison.read(app).scrolled(app)[1].0 > 0.0), "going to differences did not scroll the text");
    let mode_change =
        slowest_command(&shell, "comparison.set-view-mode", |number| MODES.get(number % MODES.len()).map(|mode| ("mode", *mode)).into_iter().collect())?;
    shell.run_command("comparison.go-to-difference", &[("index", "0")])?;
    let dropped_frames = scroll_both(&mut shell, &comparison)?;
    let typing_p99 = percentile_99(&type_at_the_right(&shell, &comparison, &now)?)?;
    // The work of the background runs on one thread here, so in a file of a language the time would be that of reading the whole file for its colors.
    let plain_file = folder.path().join("Totals.txt");
    fs::write(&plain_file, &now).context("writing the compared file without a language")?;
    let (plain_shell, plain_comparison) = shell_with_comparison(&plain_file, &earlier)?;
    let new_differences = edit_and_wait(&plain_shell, &plain_comparison)?;
    let undo_last = undo_the_last_difference(folder.path())?;
    Ok(ComparisonViewFigures { open, new_differences, typing_p99, dropped_frames, next_difference, mode_change, undo_last })
}

/// Runs the command `id` [`MOVES`] times with the arguments that `arguments` gives for each time, and returns the longest time until its frame was drawn.
fn slowest_command(shell: &EditorShell, id: &'static str, arguments: impl Fn(usize) -> Vec<(&'static str, &'static str)>) -> anyhow::Result<f64> {
    let mut slowest: f64 = 0.0;
    for number in 0..MOVES {
        let given = arguments(number);
        let started = Instant::now();
        shell.run_command(id, &given)?;
        slowest = slowest.max(started.elapsed().as_secs_f64() * 1_000.0);
        shell.settle();
    }
    Ok(slowest)
}

/// Returns the longest time that undoing the only difference took between two texts whose lines end otherwise, so that every line changes with it.
fn undo_the_last_difference(folder: &Path) -> anyhow::Result<f64> {
    let line = |number: usize, end: &str| format!("total {number} of the month{end}");
    let earlier: String = (0..UNDONE_LINES).map(|number| line(number, "\n")).collect();
    let now: String = (0..UNDONE_LINES).map(|number| line(number, if number == UNDONE_LINES / 2 { " changed\r\n" } else { "\r\n" })).collect();
    let mut slowest: f64 = 0.0;
    for number in 0..OPENINGS {
        let file = folder.join(format!("Undone{number}.txt"));
        fs::write(&file, &now).context("writing the file whose difference is undone")?;
        let (shell, comparison) = shell_with_comparison(&file, &earlier)?;
        shell.run_command("comparison.go-to-difference", &[("index", "0")])?;
        // Whoever undoes it has looked at it, and meanwhile the step is worked out in the background.
        shell.settle();
        let chosen = shell.context.read(|app| comparison.read(app).chosen_difference(&CommandArguments::default(), "undone", app));
        let chosen = chosen.map_err(|error| anyhow!("choosing the difference: {error}"))?;
        let started = Instant::now();
        let undone = shell.context.update(|app| comparison.update(app, |view, context| view.take_left_lines(&chosen, "Undo Change", context)));
        slowest = slowest.max(started.elapsed().as_secs_f64() * 1_000.0);
        undone.map_err(|error| anyhow!("undoing the difference: {error}"))?;
        ensure!(text_length(&shell, &comparison, ComparedSide::Right)? == earlier.len(), "the text is not that of the earlier version after undoing");
    }
    Ok(slowest)
}

/// Returns a shell that shows the comparison of `earlier` with `file`, with all differences found and the keyboard in it.
fn shell_with_comparison(file: &Path, earlier: &str) -> anyhow::Result<(EditorShell, Entity<ComparisonDocument>)> {
    let shell = EditorShell::new(None, false)?;
    shell.open_file(file)?;
    shell.settle();
    let (_, comparison) = open_comparison(&shell, file, earlier, 0)?;
    settle_comparison(&shell, &comparison)?;
    let tab = shell.active_document_path()?;
    shell.run_command("window.activate-document", &[("path", &tab)])?;
    shell.context.run_until_parked();
    Ok((shell, comparison))
}

/// Returns the longest time that opening the comparison took. Every one but the first takes the preview tab of the one before, whose texts have all their
/// colors, regions and differences by then, as when a person goes through the files of a review.
fn measure_opening(file: &Path, earlier: &str) -> anyhow::Result<f64> {
    let shell = EditorShell::new(None, false)?;
    shell.open_file(file)?;
    shell.settle();
    let mut slowest: f64 = 0.0;
    for number in 0..OPENINGS {
        let (milliseconds, _) = open_comparison(&shell, file, earlier, number)?;
        slowest = slowest.max(milliseconds);
        shell.settle();
    }
    Ok(slowest)
}

/// Opens the comparison of the version `number` with the text `earlier` and the file, and returns how long it took until both texts were drawn, with the tab.
fn open_comparison(shell: &EditorShell, file: &Path, earlier: &str, number: usize) -> anyhow::Result<(f64, Entity<ComparisonDocument>)> {
    let compared = ComparisonWithFile {
        file: file.to_owned(),
        earlier_path: PathBuf::from(file),
        earlier_version: format!("version{number}").into(),
        earlier_text: TextFile { text: earlier.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
        version: "Working tree".into(),
    };
    // The clock starts here: whoever opens a comparison has read the earlier text and made it ready in the background, as COMPARE-110 says. The user interface
    // thread does all that is measured, because the work that opening starts in the background runs only when the harness lets it.
    let started = Instant::now();
    // The windows are drawn at the end of the update.
    shell.context.update(|app| compared.open(app)).map_err(|error| anyhow!("opening the comparison: {error}"))?;
    let milliseconds = started.elapsed().as_secs_f64() * 1_000.0;
    let entry = shell.context.read(|app| shell.documents.read(app).active().cloned()).ok_or_else(|| anyhow!("no tab is open"))?;
    let comparison = entry.view().clone().downcast::<ComparisonDocument>().map_err(|_| anyhow!("the active tab is no comparison"))?;
    ensure!(text_length(shell, &comparison, ComparedSide::Left)? > 0, "the left text is not there when the comparison is drawn first");
    ensure!(text_length(shell, &comparison, ComparedSide::Right)? > 0, "the right text is not there when the comparison is drawn first");
    Ok((milliseconds, comparison))
}

/// Returns the length in bytes of the text on `side`.
fn text_length(shell: &EditorShell, comparison: &Entity<ComparisonDocument>, side: ComparedSide) -> anyhow::Result<usize> {
    shell
        .context
        .read(|app| comparison.read(app).editor(side).read(app).model().map(|model| model.snapshot().length().get()))
        .ok_or_else(|| anyhow!("a text is not there"))
}

/// Lets the work of the background end until the differences are there, and returns how much of the virtual clock it took.
fn settle_comparison(shell: &EditorShell, comparison: &Entity<ComparisonDocument>) -> anyhow::Result<Duration> {
    let mut waited = Duration::ZERO;
    for _ in 0..CLOCK_STEPS {
        shell.context.run_until_parked();
        if !shell.context.read(|app| comparison.read(app).is_comparing()) {
            return Ok(waited);
        }
        shell.context.executor().advance_clock(CLOCK_STEP);
        waited = waited.saturating_add(CLOCK_STEP);
    }
    bail!("the differences were not found within {waited:?} of the virtual clock")
}

/// Types a letter on lines spread over the right text, and returns the time of each key to its frame.
fn type_at_the_right(shell: &EditorShell, comparison: &Entity<ComparisonDocument>, text: &str) -> anyhow::Result<Vec<Duration>> {
    let before = text_length(shell, comparison, ComparedSide::Right)?;
    let positions = pick_positions(text, KEYS);
    let samples = positions.iter().map(|offset| type_at(shell, *offset)).collect::<anyhow::Result<Vec<Duration>>>()?;
    let after = text_length(shell, comparison, ComparedSide::Right)?;
    ensure!(after == before.saturating_add(positions.len()), "typing changed the right text from {before} to {after} bytes");
    Ok(samples)
}

/// Types a letter at `offset` of the text that has the keyboard, and returns how long it took to its frame.
fn type_at(shell: &EditorShell, offset: usize) -> anyhow::Result<Duration> {
    let argument = offset.to_string();
    shell.run_command("editor.set-selection", &[("anchor", &argument), ("head", &argument)])?;
    let keystroke = Keystroke::parse("a").context("parsing a keystroke")?;
    let mut context = shell.context.clone();
    let started = Instant::now();
    context.dispatch_keystroke(shell.window_handle, keystroke);
    Ok(started.elapsed())
}

/// Edits the right text and returns the longest time until the new differences were drawn: the pause on the virtual clock and the work on the real one.
fn edit_and_wait(shell: &EditorShell, comparison: &Entity<ComparisonDocument>) -> anyhow::Result<f64> {
    let mut slowest: f64 = 0.0;
    for number in 0..EDITS {
        type_at(shell, number.saturating_mul(1_000))?;
        ensure!(shell.context.read(|app| comparison.read(app).is_comparing()), "an edit does not begin a new comparison");
        let started = Instant::now();
        let waited = settle_comparison(shell, comparison)?;
        slowest = slowest.max((waited.saturating_add(started.elapsed())).as_secs_f64() * 1_000.0);
    }
    Ok(slowest)
}

/// Scrolls the right text with the wheel and returns how many frames took longer than one at 60 Hz. The left text has to go along.
fn scroll_both(shell: &mut EditorShell, comparison: &Entity<ComparisonDocument>) -> anyhow::Result<usize> {
    let tops = |shown: &EditorShell| shown.context.read(|app| comparison.read(app).scrolled(app).map(|(top, _, _)| top));
    let [_, before] = tops(shell);
    let event = ScrollEvent {
        position: point(px(RIGHT_TEXT_POINT.0), px(RIGHT_TEXT_POINT.1)),
        delta: ScrollDelta::Lines(point(0.0, SCROLL_LINES_PER_STEP)),
        ..ScrollEvent::default()
    };
    let mut dropped = 0_usize;
    for _ in 0..SCROLL_STEPS {
        let started = Instant::now();
        shell.window.simulate_event(event.clone());
        if started.elapsed().as_secs_f64() * 1_000.0 > FRAME_60_HZ_MS {
            dropped = dropped.saturating_add(1);
        }
    }
    let [left, right] = tops(shell);
    ensure!(right > before, "the right text did not scroll from row {before}");
    ensure!((left - right).abs() < 1.0, "the left text is at row {left} and the right one at row {right}");
    Ok(dropped)
}
