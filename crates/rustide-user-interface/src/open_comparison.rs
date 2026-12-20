//! The [`OpenComparison`] type: the two versions that the open question shows, with what was found out about them.

use std::rc::Rc;

use gpui::{App, AppContext as _, SharedString, Task};
use jiff::{Timestamp, tz::TimeZone};
use rustide_platform::PathDestination;
use rustide_text::{ComparedRow, LineComparison, LineEnding, LineIndex, TextSnapshot};
use serde_json::{Value, json};

use crate::{ComparedVersion, FileAccess, QuestionService, StatePart, VersionComparison, asked_question::on_one_line, comparison_line::drawn_columns};

/// What an agent is told before it is known whether it may read the file.
const NOT_KNOWN_YET: &str = "Rustide is still finding out whether AI agents may read this file. Read the state again.";

/// One of the two sides of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComparisonSide {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

impl ComparisonSide {
    /// Both, from left to right.
    pub(crate) const BOTH: [Self; 2] = [Self::Left, Self::Right];

    /// Returns its name in the state and in the names of elements.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Returns the line that `row` has on this side.
    pub(crate) const fn line_in(self, row: &ComparedRow) -> Option<LineIndex> {
        match self {
            Self::Left => row.left,
            Self::Right => row.right,
        }
    }
}

/// What was found out in the background about two versions.
#[derive(Debug)]
pub(crate) struct ComparedLines {
    /// The lines beside each other, or `None` when one of the versions cannot be shown.
    pub(crate) lines: Option<LineComparison>,
    /// How many columns the widest line takes.
    pub(crate) widest_columns: usize,
    /// The headings of the left and the right version, as the user reads them.
    headings: [SharedString; 2],
    /// Where the path of the file leads, which decides whether an agent may read the texts.
    destination: PathDestination,
}

/// The two versions that the open question shows. The comparison is there a moment later than the question.
#[derive(Debug, Clone)]
pub(crate) struct OpenComparison {
    /// The versions.
    pub(crate) versions: Rc<VersionComparison>,
    /// What was found out about them, once it is there.
    pub(crate) compared: Option<Rc<ComparedLines>>,
    /// Which difference is shown, counted from 0.
    pub(crate) current: Option<usize>,
    /// Compares the versions.
    _comparing: Rc<Task<()>>,
}

impl OpenComparison {
    /// Takes `versions`, and begins to compare them in the background.
    pub(crate) fn new(mut versions: VersionComparison, app: &App) -> Self {
        versions.left.heading = on_one_line(&versions.left.heading);
        versions.right.heading = on_one_line(&versions.right.heading);
        let compared = versions.clone();
        let comparing = app.background_spawn(async move { compare(&compared) });
        let task = app.spawn(async move |later_app| {
            let found = comparing.await;
            later_app.update(|update_app| QuestionService::set_compared(update_app, found));
        });
        Self { versions: Rc::new(versions), compared: None, current: None, _comparing: Rc::new(task) }
    }

    /// Takes what was found out, and goes to the first difference.
    pub(crate) fn set_compared(&mut self, compared: ComparedLines) {
        self.current = compared.lines.as_ref().filter(|lines| !lines.differences().is_empty()).map(|_| 0);
        self.compared = Some(Rc::new(compared));
    }

    /// Returns the version on `side`.
    pub(crate) fn version(&self, side: ComparisonSide) -> &ComparedVersion {
        self.versions.version(side)
    }

    /// Returns the heading over `side`: what that version is, when it was written, and how, if that is all that differs.
    pub(crate) fn heading(&self, side: ComparisonSide) -> SharedString {
        let Some(compared) = &self.compared else { return dated_heading(self.version(side), [None; 2]) };
        let [left, right] = &compared.headings;
        match side {
            ComparisonSide::Left => left.clone(),
            ComparisonSide::Right => right.clone(),
        }
    }

    /// Returns the rows, which are none until they are found out, and when a version cannot be shown.
    pub(crate) fn rows(&self) -> &[ComparedRow] {
        self.lines().map_or(&[], LineComparison::rows)
    }

    /// Returns how many places there are where the versions differ.
    pub(crate) fn difference_count(&self) -> usize {
        self.lines().map_or(0, |lines| lines.differences().len())
    }

    /// Returns the first row of the difference that is shown.
    pub(crate) fn current_row(&self) -> Option<usize> {
        self.lines()?.differences().get(self.current?).map(|rows| rows.start)
    }

    /// Returns the number of the difference after the one that is shown, or before it unless `is_forward`.
    pub(crate) fn neighbor(&self, is_forward: bool) -> Option<usize> {
        let current = self.current?;
        let wanted = if is_forward { current.checked_add(1)? } else { current.checked_sub(1)? };
        (wanted < self.difference_count()).then_some(wanted)
    }

    /// Returns the part `comparison` of the state of the question, with the rows of `part`. Who may not read the file gets none, and why (SOLSTATE-006).
    pub(crate) fn to_json(&self, part: StatePart, app: &App) -> Value {
        let refusal = self.refusal(app);
        let rows: Vec<Value> =
            if refusal.is_some() { Vec::new() } else { self.rows().iter().skip(part.start()).take(part.count()).map(|row| self.row_to_json(row)).collect() };
        let side = |side: ComparisonSide| {
            let version = self.version(side);
            json!({ "heading": self.heading(side).as_ref(), "size": version.size, "reason": version.content.reason().map(SharedString::as_ref) })
        };
        json!({
            "path": self.versions.path.to_string_lossy(),
            "number": self.versions.number,
            "count": self.versions.count,
            "left": side(ComparisonSide::Left),
            "right": side(ComparisonSide::Right),
            "rows": rows,
            "rowCount": self.rows().len(),
            "differenceCount": self.difference_count(),
            "currentDifference": self.current.map(|index| index.saturating_add(1)),
            "refusal": refusal,
        })
    }

    /// Returns the lines beside each other, once they are found out.
    fn lines(&self) -> Option<&LineComparison> {
        self.compared.as_ref()?.lines.as_ref()
    }

    /// Returns why the one who reads the state does not get the texts.
    fn refusal(&self, app: &App) -> Option<String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() {
            return None;
        }
        let Some(compared) = &self.compared else { return Some(NOT_KNOWN_YET.to_owned()) };
        access.check(&self.versions.path, Some(&compared.destination)).err()
    }

    /// Returns `row` for the state.
    fn row_to_json(&self, row: &ComparedRow) -> Value {
        let text = |side: ComparisonSide| {
            let (text, _) = self.version(side).content.text()?;
            Some(text.line_text(side.line_in(row)?)?.into_owned())
        };
        json!({ "left": text(ComparisonSide::Left), "right": text(ComparisonSide::Right), "isEqual": row.is_equal })
    }
}

/// Compares the two versions of `versions`. This takes time.
fn compare(versions: &VersionComparison) -> ComparedLines {
    let destination = PathDestination::of(&versions.path);
    let (left, right) = (&versions.left, &versions.right);
    let mut compared = ComparedLines { lines: None, widest_columns: 0, headings: [left, right].map(|version| dated_heading(version, [None; 2])), destination };
    let Some(((left_text, left_encoding), (right_text, right_encoding))) = left.content.text().zip(right.content.text()) else { return compared };
    let lines = LineComparison::new(left_text, right_text);
    if lines.differences().is_empty() {
        let (left_ends, right_ends) = (line_ends_of(left_text), line_ends_of(right_text));
        let (left_written, right_written) = ((left_encoding.name(), left_ends), (right_encoding.name(), right_ends));
        let if_other = |own: &'static str, other: &str| (own != other).then_some(own);
        compared.headings = [(left, left_written, right_written), (right, right_written, left_written)]
            .map(|(version, own, other)| dated_heading(version, [if_other(own.0, other.0), if_other(own.1, other.1)]));
    }
    compared.lines = Some(lines);
    compared.widest_columns = widest_line(left_text).max(widest_line(right_text));
    compared
}

/// Returns the heading of `version` with its date and time, and with the names in `written` of what it is written in.
fn dated_heading(version: &ComparedVersion, written: [Option<&'static str>; 2]) -> SharedString {
    let time = Timestamp::try_from(version.modified).map(|modified| modified.to_zoned(TimeZone::system()).strftime("%Y-%m-%d %H:%M:%S").to_string());
    let parts = [Some(version.heading.to_string()), time.ok()].into_iter().flatten();
    parts.chain(written.into_iter().flatten().map(str::to_owned)).collect::<Vec<_>>().join(", ").into()
}

/// Returns how many columns the widest line of `text` takes when it is drawn.
fn widest_line(text: &TextSnapshot) -> usize {
    text.line_texts_above(LineIndex::new(text.line_count())).map(|line| drawn_columns(&line)).max().unwrap_or(0)
}

/// Returns what the lines of `text` end with, in words.
fn line_ends_of(text: &TextSnapshot) -> &'static str {
    let content = text.to_text();
    let Some(first) = LineEnding::detect(&content) else { return "no line ends" };
    let count_of = |end: LineEnding| content.matches(end.as_str()).count();
    let is_only_one = match first {
        LineEnding::CarriageReturnLineFeed => {
            let pairs = count_of(first);
            count_of(LineEnding::LineFeed) == pairs && count_of(LineEnding::CarriageReturn) == pairs
        }
        LineEnding::LineFeed => count_of(LineEnding::CarriageReturn) == 0,
        LineEnding::CarriageReturn => count_of(LineEnding::LineFeed) == 0,
    };
    if is_only_one { first.name() } else { "mixed line ends" }
}

#[cfg(test)]
#[path = "../tests/unit/open_comparison.rs"]
mod tests;
