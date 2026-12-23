//! The [`TestDetails`] type: what the Test Explorer says of the one selected row (TESTEXP-050 to TESTEXP-053).

use std::{path::Path, sync::Arc};

use gpui::{
    AnyElement, App, Div, Font, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, editor_font, icon, to_color};
use serde_json::{Value, json};

use crate::{
    TestExplorerService, TestItem, TestState,
    result_text::{ResultText, ResultTexts, kept_part},
    stack_trace::StackTraceLine,
    test_commands::{GO_TO_STACK_ENTRY, GO_TO_TEST},
    test_duration::duration_text,
    test_rows::TestRow,
};

/// The debug selector of the link to the source of the test, which only tests use.
const SOURCE_LINK: &str = "test-explorer-details-source";

/// The identifier of a line of the stack trace that is a link, and the start of its debug selector, which ends in the line's place among the lines shown.
const STACK_ENTRY_LINK: &str = "test-explorer-details-stack-entry";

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

    /// Returns the details below their buttons, as they are drawn, with `stack_trace` as the lines of the stack trace of a test (TESTEXP-052), while the
    /// solution in `solution_folder` is open (TESTEXP-027).
    pub(crate) fn render(&self, (stack_trace, solution_folder): (&[StackTraceLine], Option<&Path>), theme: &Theme, window: &Window, app: &mut App) -> Div {
        let code = editor_font(&theme.fonts, window, app);
        let content = div().flex().flex_col().p(px(theme.metrics.test_explorer_details_inset.get())).text_color(to_color(theme.colors.text_primary));
        match self {
            Self::Empty => content,
            Self::Test(row) => {
                let source = row.test.as_deref().and_then(|test| test.openable_source(solution_folder));
                render_test((row, source, stack_trace), content, &code, theme, window)
            }
            Self::Group(row) => render_group(row, content, &code, theme, window),
        }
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
fn cut_note(theme: &Theme) -> Div {
    div().flex_none().text_color(to_color(theme.colors.text_secondary)).child(CUT_NOTE)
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

/// Adds the details of the test `row` to `content`, with a link to `source`, if it has one that is opened, and `stack_trace` as the lines of its stack
/// trace.
fn render_test(
    (row, source, stack_trace): (&TestRow, Option<(&Path, u32)>, &[StackTraceLine]),
    content: Div,
    code: &Font,
    theme: &Theme,
    window: &Window,
) -> Div {
    let (name, is_name_cut) = shown_name(row);
    let source = source.map(|(path, source_line)| {
        let link = div()
            .id(SOURCE_LINK)
            .debug_selector(|| SOURCE_LINK.to_owned())
            .cursor_pointer()
            .text_color(to_color(theme.colors.link_text))
            .child(kept_part(&file_name(path)).0.to_owned())
            .on_click(|_, _, click_app| click_app.defer(|app| drop(CommandDispatcher::run(GO_TO_TEST, &CommandArguments::default(), app))));
        line(theme).child(icon("file", window)).child("Source:").child(link).child(line_text(source_line))
    });
    let duration = row
        .duration_microseconds
        .map(|microseconds| line(theme).child(icon("test-waiting", window)).child("Duration:").child(number(duration_text(microseconds), code, theme)));
    let texts = row.texts.as_deref();
    let text_section = |label: &'static str, text: Option<&ResultText>| {
        text.map(|kept| {
            let lines = kept.text.lines().map(|shown| text_line(SharedString::from(shown.to_owned())).into_any_element());
            render_section(label, lines, kept.is_cut, code, theme)
        })
    };
    let stack_trace_section = texts.and_then(|all| all.stack_trace.as_ref()).map(|kept| {
        let lines = stack_trace.iter().enumerate().map(|(entry, shown)| stack_line(entry, shown, theme));
        render_section("Stack Trace:", lines, kept.is_cut, code, theme)
    });
    content
        .child(heading("Test Detail Summary", theme))
        .child(line(theme).child(icon(row.state.icon(row.is_outdated), window)).child(name.to_owned()))
        .children(is_name_cut.then(|| cut_note(theme)))
        .children(source)
        .children(duration)
        .children(text_section("Message:", texts.and_then(|all| all.message.as_ref())))
        .children(stack_trace_section)
        .children(text_section("Standard Output:", texts.and_then(|all| all.standard_output.as_ref())))
}

/// Returns the section `label` of the details with `lines` in the editor's font, and a note when the text that they are of was cut (TESTEXP-130).
fn render_section(label: &'static str, lines: impl Iterator<Item = AnyElement>, is_cut: bool, code: &Font, theme: &Theme) -> Div {
    let note = is_cut.then(|| cut_note(theme));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(line(theme).child(label))
        .child(div().flex().flex_col().font(code.clone()).text_size(px(theme.fonts.editor_size.get())).children(lines))
        .children(note)
}

/// Returns the line `text` of a text of the test framework, unchanged (TESTEXP-051).
fn text_line(text: SharedString) -> Div {
    div().flex_none().whitespace_nowrap().child(text)
}

/// Returns the line `shown` of the stack trace, which is the line `entry` among those shown: a link in the theme's color of links that opens its file
/// when it is one, and plain text otherwise (TESTEXP-052).
fn stack_line(entry: usize, shown: &StackTraceLine, theme: &Theme) -> AnyElement {
    let text = text_line(shown.text.clone());
    if shown.link().is_none() {
        return text.into_any_element();
    }
    text.id((STACK_ENTRY_LINK, entry))
        .debug_selector(move || format!("{STACK_ENTRY_LINK}-{entry}"))
        .cursor_pointer()
        .text_color(to_color(theme.colors.link_text))
        .on_click(move |_, _, click_app| {
            click_app.defer(move |app| drop(CommandDispatcher::run(GO_TO_STACK_ENTRY, &CommandArguments::default().with("entry", entry.to_string()), app)));
        })
        .into_any_element()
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

/// Adds the details of the group `row` to `content`.
fn render_group(row: &TestRow, content: Div, code: &Font, theme: &Theme, window: &Window) -> Div {
    let duration = row
        .duration_microseconds
        .map(|microseconds| line(theme).child(icon("test-waiting", window)).child("Total Duration:").child(number(duration_text(microseconds), code, theme)));
    let outcome_lines =
        outcomes(row).into_iter().map(|(state, text)| line(theme).child(icon(state.icon(false), window)).child(number(text, code, theme)).into_any_element());
    let (name, is_name_cut) = shown_name(row);
    content
        .child(heading("Group Summary", theme))
        .child(line(theme).child(name.to_owned()))
        .children(is_name_cut.then(|| cut_note(theme)))
        .child(line(theme).child("Tests in group:").child(number(row.test_count.to_string(), code, theme)))
        .children(duration)
        .child(line(theme).child("Outcomes"))
        .children(outcome_lines)
}

#[cfg(test)]
#[path = "../tests/unit/test_details.rs"]
mod tests;
