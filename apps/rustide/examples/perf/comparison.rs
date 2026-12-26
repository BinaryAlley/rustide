//! The mode `comparison` of the harness: working out all differences between two texts of 100,000 lines (COMPARE-110).

use std::{fmt::Write as _, sync::atomic::AtomicBool, time::Instant};

use anyhow::{Context as _, ensure};
use rustide_text::{TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

/// How many lines each text has.
const LINE_COUNT: usize = 100_000;

/// How many differences are spread over them.
const DIFFERENCE_COUNT: usize = 1_000;

/// How often each comparison is timed. The slowest one counts.
const REPETITIONS: usize = 5;

/// What was measured, in milliseconds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ComparisonFigures {
    /// All differences between two texts with [`DIFFERENCE_COUNT`] of them, by line and by word.
    pub(crate) all_differences: f64,
    /// The same for two texts without an equal line.
    pub(crate) nothing_equal: f64,
}

/// Returns two texts with [`DIFFERENCE_COUNT`] differences. The first of them has lines that only the second text has.
pub(crate) fn compared_texts() -> anyhow::Result<(String, String)> {
    Ok((edited_text()?.to_text(), made_text(|_| Some("total"))?.to_text()))
}

/// Compares both pairs of texts.
pub(crate) fn measure_comparisons() -> anyhow::Result<ComparisonFigures> {
    let left = made_text(|_| Some("total"))?;
    let edited = edited_text()?;
    let other = made_text(|_| Some("changedSum"))?;
    let all_differences = slowest(&left, &edited, DIFFERENCE_COUNT)?;
    let nothing_equal = slowest(&left, &other, 1)?;
    Ok(ComparisonFigures { all_differences, nothing_equal })
}

/// Returns the text that differs from the plain one in [`DIFFERENCE_COUNT`] places: in every fourth a line is missing, and in the others words are changed.
fn edited_text() -> anyhow::Result<TextSnapshot> {
    made_text(|line| match (line % (LINE_COUNT / DIFFERENCE_COUNT), line / (LINE_COUNT / DIFFERENCE_COUNT) % 4) {
        (50, 0) => None,
        (50..53, 1) | (50, _) => Some("changedSum"),
        _ => Some("total"),
    })
}

/// Returns the longest time that comparing `left` with `right` took. It has to find `difference_count` differences.
fn slowest(left: &TextSnapshot, right: &TextSnapshot, difference_count: usize) -> anyhow::Result<f64> {
    let mut slowest: f64 = 0.0;
    for _ in 0..REPETITIONS {
        let begin = Instant::now();
        let comparison = TextComparison::try_new(left, right, WhiteSpaceAtEnds::Ignored, &AtomicBool::new(false)).context("the comparison was stopped")?;
        slowest = slowest.max(begin.elapsed().as_secs_f64() * 1_000.0);
        ensure!(comparison.difference_count() == difference_count, "{} differences instead of {difference_count}", comparison.difference_count());
    }
    Ok(slowest)
}

/// Returns a text of [`LINE_COUNT`] lines, each with the name that `name_in` gives for it; without one the line is left out.
fn made_text(name_in: impl Fn(usize) -> Option<&'static str>) -> anyhow::Result<TextSnapshot> {
    let mut text = String::new();
    for line in 0..LINE_COUNT {
        if let Some(name) = name_in(line) {
            writeln!(text, "        {name} += Calculate(items[{line}], \"text number {line}\"); // Line {line}").context("writing a line")?;
        }
    }
    // Without a line break at the end, no empty line that both texts have follows the last one.
    Ok(TextSnapshot::new(text.trim_end(), TextVersion::default()))
}
