//! The [`TestDetails`] type: what the Test Explorer says of the one selected row (TESTEXP-050 to TESTEXP-053).

use std::path::Path;

use gpui::{
    App, Div, Font, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, editor_font, icon, to_color};
use serde_json::{Value, json};

use crate::{TestExplorerService, TestState, result_text::ResultText, test_commands::GO_TO_TEST, test_duration::duration_text, test_rows::TestRow};

/// The debug selector of the link to the source of the test, which only tests use.
const SOURCE_LINK: &str = "test-explorer-details-source";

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

    /// Returns the details as the window's state has them, with their buttons as `toolbar`. A text is given as far as it is kept, and a field beside it says
    /// whether it was cut (TESTEXP-130).
    pub(crate) fn state(&self, toolbar: &Value) -> Value {
        match self {
            Self::Empty => json!({ "kind": "empty", "toolbar": toolbar }),
            Self::Test(row) => {
                let test = row.test.as_deref();
                let source = test
                    .and_then(|found| found.source.as_ref())
                    .map(|(path, line)| json!({ "file": file_name(path), "path": path.display().to_string(), "line": line, "text": line_text(*line) }));
                let texts = row.texts.as_deref();
                let text_of = |text: Option<&ResultText>| text.map(|kept| kept.text.to_string());
                let is_cut = |text: Option<&ResultText>| text.is_some_and(|kept| kept.is_cut);
                let (message, stack_trace, standard_output) = (
                    texts.and_then(|all| all.message.as_ref()),
                    texts.and_then(|all| all.stack_trace.as_ref()),
                    texts.and_then(|all| all.standard_output.as_ref()),
                );
                json!({
                    "kind": "test",
                    "toolbar": toolbar,
                    "heading": "Test Detail Summary",
                    "name": test.map_or(row.name.as_str(), |found| found.fully_qualified_name.as_str()),
                    "state": row.state.name(),
                    "isOutdated": row.is_outdated,
                    "source": source,
                    "duration": row.duration_microseconds.map(duration_text),
                    "message": text_of(message),
                    "isMessageCut": is_cut(message),
                    "stackTrace": text_of(stack_trace),
                    "isStackTraceCut": is_cut(stack_trace),
                    "standardOutput": text_of(standard_output),
                    "isStandardOutputCut": is_cut(standard_output),
                })
            }
            Self::Group(row) => {
                let outcomes: Vec<Value> = outcomes(row).into_iter().map(|(state, text)| json!({ "state": state.name(), "text": text })).collect();
                json!({
                    "kind": "group",
                    "toolbar": toolbar,
                    "heading": "Group Summary",
                    "name": group_name(row),
                    "testCount": row.test_count,
                    "duration": row.duration_microseconds.map(duration_text),
                    "outcomes": outcomes,
                })
            }
        }
    }

    /// Returns the details below their buttons, as they are drawn.
    pub(crate) fn render(&self, theme: &Theme, window: &Window, app: &mut App) -> Div {
        let code = editor_font(&theme.fonts, window, app);
        let content = div().flex().flex_col().p(px(theme.metrics.test_explorer_details_inset.get())).text_color(to_color(theme.colors.text_primary));
        match self {
            Self::Empty => content,
            Self::Test(row) => render_test(row, content, &code, theme, window),
            Self::Group(row) => render_group(row, content, &code, theme, window),
        }
    }
}

/// Returns the name of the group `row` without its number of tests.
fn group_name(row: &TestRow) -> &str {
    row.name.strip_suffix(&format!(" ({})", row.test_count)).unwrap_or(&row.name)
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

/// Returns a line of the details: the parts of it side by side, as tall as a row of the list.
fn line(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(px(theme.metrics.list_leading_icon_gap.get()))
        .min_h(px(theme.metrics.list_row_height.get()))
        .whitespace_nowrap()
}

/// Returns `text` in the editor's font, bold, as the numbers of the details are written (TESTEXP-053).
fn number(text: String, code: &Font, theme: &Theme) -> Div {
    div().font(code.clone()).text_size(px(theme.fonts.editor_size.get())).font_weight(FontWeight::BOLD).child(text)
}

/// Returns the heading `text` of the details, bold.
fn heading(text: &'static str, theme: &Theme) -> Div {
    line(theme).font_weight(FontWeight::BOLD).child(text)
}

/// Adds the details of the test `row` to `content`.
fn render_test(row: &TestRow, content: Div, code: &Font, theme: &Theme, window: &Window) -> Div {
    let test = row.test.as_deref();
    let name = test.map_or_else(|| row.name.clone(), |found| found.fully_qualified_name.clone());
    let source = test.and_then(|found| found.source.as_ref()).map(|(path, source_line)| {
        let link = div()
            .id(SOURCE_LINK)
            .debug_selector(|| SOURCE_LINK.to_owned())
            .cursor_pointer()
            .text_color(to_color(theme.colors.link_text))
            .child(file_name(path))
            .on_click(|_, _, click_app| click_app.defer(|app| drop(CommandDispatcher::run(GO_TO_TEST, &CommandArguments::default(), app))));
        line(theme).child(icon("file", window)).child("Source:").child(link).child(line_text(*source_line))
    });
    let duration = row
        .duration_microseconds
        .map(|microseconds| line(theme).child(icon("test-waiting", window)).child("Duration:").child(number(duration_text(microseconds), code, theme)));
    let texts = row.texts.as_deref();
    let sections = [
        ("Message:", texts.and_then(|all| all.message.as_ref())),
        ("Stack Trace:", texts.and_then(|all| all.stack_trace.as_ref())),
        ("Standard Output:", texts.and_then(|all| all.standard_output.as_ref())),
    ];
    content
        .child(heading("Test Detail Summary", theme))
        .child(line(theme).child(icon(row.state.icon(row.is_outdated), window)).child(name))
        .children(source)
        .children(duration)
        .children(sections.into_iter().filter_map(|(label, text)| Some(render_text(label, text?, code, theme))))
}

/// Returns the section `label` of the details with the lines of `text` in the editor's font, unchanged (TESTEXP-051), and a note when the text was cut.
fn render_text(label: &'static str, text: &ResultText, code: &Font, theme: &Theme) -> Div {
    let lines = text.text.lines().map(|shown| div().flex_none().whitespace_nowrap().child(SharedString::from(shown.to_owned())));
    let note = text.is_cut.then(|| div().flex_none().text_color(to_color(theme.colors.text_secondary)).child(CUT_NOTE));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(line(theme).child(label))
        .child(div().flex().flex_col().font(code.clone()).text_size(px(theme.fonts.editor_size.get())).children(lines))
        .children(note)
}

/// Adds the details of the group `row` to `content`.
fn render_group(row: &TestRow, content: Div, code: &Font, theme: &Theme, window: &Window) -> Div {
    let duration = row
        .duration_microseconds
        .map(|microseconds| line(theme).child(icon("test-waiting", window)).child("Total Duration:").child(number(duration_text(microseconds), code, theme)));
    let outcome_lines =
        outcomes(row).into_iter().map(|(state, text)| line(theme).child(icon(state.icon(false), window)).child(number(text, code, theme)).into_any_element());
    content
        .child(heading("Group Summary", theme))
        .child(line(theme).child(group_name(row).to_owned()))
        .child(line(theme).child("Tests in group:").child(number(row.test_count.to_string(), code, theme)))
        .children(duration)
        .child(line(theme).child("Outcomes"))
        .children(outcome_lines)
}

#[cfg(test)]
#[path = "../tests/unit/test_details.rs"]
mod tests;
