//! The [`TestDetails`] type: what the Test Explorer says of the one selected row (TESTEXP-050 to TESTEXP-053).

use std::{iter, path::Path, sync::Arc};

use serde_json::{Value, json};

use crate::{
    TestExplorerService, TestItem, TestState,
    detail_line::{DetailLine, DetailTextKind},
    details_selection::ShownTexts,
    result_text::{ResultText, ResultTexts, kept_part},
    stack_trace::StackTraceLine,
    test_duration::duration_text,
    test_rows::TestRow,
};

/// The states in the order in which the details of a group list them: that of their names (TESTEXP-053).
const OUTCOME_ORDER: [TestState; 4] = [TestState::Failed, TestState::NotRun, TestState::Passed, TestState::Skipped];

/// What the details say that a text was cut, in the place of what was left out (TESTEXP-130).
const CUT_NOTE: &str = "The text goes on. Only its beginning is kept.";

/// What the details show: the one selected row, or nothing when no row or several are selected (TESTEXP-050).
#[derive(Debug, Clone)]
pub(crate) enum TestDetails {
    /// Nothing but the buttons.
    Empty,
    /// A test.
    Test(TestRow),
    /// A group of tests.
    Group(TestRow),
}

impl TestDetails {
    /// Returns the details for what is selected in `service`. This looks at one row, however many there are.
    pub(crate) fn of(service: &TestExplorerService) -> Self {
        let selection = service.selection();
        if selection.count() != 1 {
            return Self::Empty;
        }
        match selection.current_selected(service.rows()).and_then(|key| service.rows().row(key)) {
            None => Self::Empty,
            Some(row) if row.test.is_some() => Self::Test(row.clone()),
            Some(row) => Self::Group(row.clone()),
        }
    }

    /// Returns the texts of the result of the test that the details show, or `None` when they show no test or the test has no result.
    pub(crate) const fn texts(&self) -> Option<&Arc<ResultTexts>> {
        match self {
            Self::Test(row) => row.texts.as_ref(),
            Self::Empty | Self::Group(_) => None,
        }
    }

    /// Returns the details as the window's state has them, with their buttons as `toolbar`. A text is given as far as it is kept, and a field beside it says
    /// whether it was cut (TESTEXP-130). `stack_trace` are the lines of the stack trace that the details show of a test (TESTEXP-052), and `solution_folder` is
    /// the folder of the open solution (TESTEXP-027).
    pub(crate) fn state(&self, toolbar: &Value, stack_trace: &[StackTraceLine], solution_folder: Option<&Path>) -> Value {
        match self {
            Self::Empty => json!({ "kind": "empty", "toolbar": toolbar }),
            Self::Test(row) => {
                let (name, is_name_cut) = shown_name(row);
                let source = row.test.as_deref().and_then(|found| source_state(found, solution_folder));
                let texts = row.texts.as_deref();
                let text_of = |text: Option<&ResultText>| text.map(|kept| kept.text.to_string());
                let is_cut = |text: Option<&ResultText>| text.is_some_and(|kept| kept.is_cut);
                let (message, stack_trace_text, standard_output) = (
                    texts.and_then(|all| all.message.as_ref()),
                    texts.and_then(|all| all.stack_trace.as_ref()),
                    texts.and_then(|all| all.standard_output.as_ref()),
                );
                json!({
                    "kind": "test",
                    "toolbar": toolbar,
                    "heading": "Test Detail Summary",
                    "name": name,
                    "isNameCut": is_name_cut,
                    "state": row.state.name(),
                    "isOutdated": row.is_outdated,
                    "source": source,
                    "duration": row.duration_microseconds.map(duration_text),
                    "message": text_of(message),
                    "isMessageCut": is_cut(message),
                    "stackTrace": text_of(stack_trace_text),
                    "isStackTraceCut": is_cut(stack_trace_text),
                    "stackTraceLines": stack_trace.iter().map(stack_line_state).collect::<Vec<Value>>(),
                    "standardOutput": text_of(standard_output),
                    "isStandardOutputCut": is_cut(standard_output),
                })
            }
            Self::Group(row) => {
                let outcomes: Vec<Value> = outcomes(row).into_iter().map(|(state, text)| json!({ "state": state.name(), "text": text })).collect();
                let (name, is_name_cut) = shown_name(row);
                json!({
                    "kind": "group",
                    "toolbar": toolbar,
                    "heading": "Group Summary",
                    "name": name,
                    "isNameCut": is_name_cut,
                    "testCount": row.test_count,
                    "duration": row.duration_microseconds.map(duration_text),
                    "outcomes": outcomes,
                })
            }
        }
    }

    /// Returns the lines of the details below their buttons, with `stack_trace` as the lines of the stack trace of a test (TESTEXP-052), while the solution in
    /// `solution_folder` is open (TESTEXP-027). They are drawn, selected and copied as they are here.
    pub(crate) fn lines(&self, stack_trace: &[StackTraceLine], solution_folder: Option<&Path>) -> Vec<DetailLine> {
        match self {
            Self::Empty => Vec::new(),
            Self::Test(row) => test_lines(row, row.test.as_deref().and_then(|test| test.openable_source(solution_folder)), stack_trace),
            Self::Group(row) => group_lines(row),
        }
    }

    /// Returns the texts of `lines`, which these details show, for selecting in them (TESTEXP-050).
    pub(crate) fn shown_texts(&self, lines: &[DetailLine]) -> ShownTexts {
        let row = match self {
            Self::Empty => None,
            Self::Test(row) | Self::Group(row) => Some(row.key),
        };
        ShownTexts::new(row, lines)
    }
}
/// Returns the name of the group `row` without its number of tests.
fn group_name(row: &TestRow) -> &str {
    row.name.strip_suffix(&format!(" ({})", row.test_count)).unwrap_or(&row.name)
}

/// Returns the name that the details show of `row`, as far as a state keeps a text, and whether it was cut (TESTEXP-130): the fully qualified name of a
/// test, and the name of a group without its number of tests.
fn shown_name(row: &TestRow) -> (&str, bool) {
    kept_part(row.test.as_deref().map_or_else(|| group_name(row), |test| test.fully_qualified_name.as_str()))
}

/// Returns the source of `test`, if the test program named one, as the window's state has it: the name of the file and its path, each as far as a state keeps
/// a text and with a field that says whether it was cut (TESTEXP-130), the line, the line as the details write it, and whether the details have a link to it,
/// which they have not to a file that is not opened (TESTEXP-027).
fn source_state(test: &TestItem, solution_folder: Option<&Path>) -> Option<Value> {
    let (path, line) = test.source.as_ref()?;
    let (whole_name, whole_path) = (file_name(path), path.to_string_lossy());
    let ((file, is_file_cut), (kept_path, is_path_cut)) = (kept_part(&whole_name), kept_part(&whole_path));
    Some(json!({
        "file": file,
        "isFileCut": is_file_cut,
        "path": kept_path,
        "isPathCut": is_path_cut,
        "line": line,
        "text": line_text(*line),
        "isLink": test.openable_source(solution_folder).is_some(),
    }))
}

/// Returns the note that a text which the details show was cut, in the place of what was left out (TESTEXP-130).
fn cut_note() -> DetailLine {
    DetailLine::text(CUT_NOTE.into(), DetailTextKind::Note)
}

/// Returns the lines under "Outcomes" for the group `row`: for each state that occurs among its tests, the number and the state's name.
fn outcomes(row: &TestRow) -> Vec<(TestState, String)> {
    let count_of = |state: TestState| row.counts.get(state.place()).copied().unwrap_or(0);
    OUTCOME_ORDER.into_iter().filter(|state| count_of(*state) > 0).map(|state| (state, format!("{} {}", count_of(state), state.label()))).collect()
}

/// Returns the name of the file at `path` without its folder, or the whole path when it does not end in a name.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// Returns how the details write the line `line` of a file.
fn line_text(line: u32) -> String {
    format!("line {line}")
}

/// Returns the line with the time that `row` took after `label`, if it has one.
fn duration_line(row: &TestRow, label: &'static str) -> Option<DetailLine> {
    let duration = duration_text(row.duration_microseconds?);
    Some(DetailLine::row(Some("test-waiting"), [(label.into(), DetailTextKind::Plain), (duration.into(), DetailTextKind::Number)]))
}

/// Returns the lines of the details of the test `row`, with a link to `source`, if it has one that is opened, and `stack_trace` as the lines of its stack
/// trace.
fn test_lines(row: &TestRow, source: Option<(&Path, u32)>, stack_trace: &[StackTraceLine]) -> Vec<DetailLine> {
    let (name, is_name_cut) = shown_name(row);
    let mut lines = vec![
        DetailLine::row(None, [("Test Detail Summary".into(), DetailTextKind::Heading)]),
        DetailLine::row(Some(row.state.icon(row.is_outdated)), [(name.to_owned().into(), DetailTextKind::Plain)]),
    ];
    lines.extend(is_name_cut.then(cut_note));
    lines.extend(source.map(|(path, source_line)| {
        let link = kept_part(&file_name(path)).0.to_owned();
        let texts =
            [("Source:".into(), DetailTextKind::Plain), (link.into(), DetailTextKind::SourceLink), (line_text(source_line).into(), DetailTextKind::Plain)];
        DetailLine::row(Some("file"), texts)
    }));
    lines.extend(duration_line(row, "Duration:"));
    let Some(texts) = row.texts.as_deref() else { return lines };
    if let Some(message) = &texts.message {
        lines.extend(section("Message:", code_lines(message), message.is_cut));
    }
    if let Some(trace) = &texts.stack_trace {
        let entries = stack_trace.iter().enumerate().map(|(entry, shown)| {
            let kind = if shown.link().is_some() { DetailTextKind::StackEntryLink(entry) } else { DetailTextKind::Code };
            DetailLine::text(shown.text.clone(), kind)
        });
        lines.extend(section("Stack Trace:", entries, trace.is_cut));
    }
    if let Some(output) = &texts.standard_output {
        lines.extend(section("Standard Output:", code_lines(output), output.is_cut));
    }
    lines
}

/// Returns the lines of `text`, a text of the test framework, unchanged (TESTEXP-051).
fn code_lines(text: &ResultText) -> impl Iterator<Item = DetailLine> {
    text.text.lines().map(|shown| DetailLine::text(shown.to_owned().into(), DetailTextKind::Code))
}

/// Returns the section `label` of the details with `lines`, and a note when the text that they are of was cut (TESTEXP-130).
fn section(label: &'static str, lines: impl Iterator<Item = DetailLine>, is_cut: bool) -> impl Iterator<Item = DetailLine> {
    let heading = DetailLine::row(None, [(label.into(), DetailTextKind::Plain)]);
    iter::once(heading).chain(lines).chain(is_cut.then(cut_note))
}
/// Returns the line `shown` of the stack trace as the window's state lists it: its text, the file and the line that it names, and whether it is a link.
fn stack_line_state(shown: &StackTraceLine) -> Value {
    let place = shown.place.as_ref();
    let text: &str = &shown.text;
    json!({
        "text": text,
        "file": place.map(|(file, _)| file.display().to_string()),
        "line": place.map(|(_, line)| *line),
        "isLink": shown.is_link,
    })
}

/// Returns the lines of the details of the group `row`.
fn group_lines(row: &TestRow) -> Vec<DetailLine> {
    let (name, is_name_cut) = shown_name(row);
    let mut lines = vec![
        DetailLine::row(None, [("Group Summary".into(), DetailTextKind::Heading)]),
        DetailLine::row(None, [(name.to_owned().into(), DetailTextKind::Plain)]),
    ];
    lines.extend(is_name_cut.then(cut_note));
    let test_count = row.test_count.to_string();
    lines.push(DetailLine::row(None, [("Tests in group:".into(), DetailTextKind::Plain), (test_count.into(), DetailTextKind::Number)]));
    lines.extend(duration_line(row, "Total Duration:"));
    lines.push(DetailLine::row(None, [("Outcomes".into(), DetailTextKind::Plain)]));
    lines.extend(outcomes(row).into_iter().map(|(state, text)| DetailLine::row(Some(state.icon(false)), [(text.into(), DetailTextKind::Number)])));
    lines
}
#[cfg(test)]
#[path = "../tests/unit/test_details.rs"]
mod tests;
