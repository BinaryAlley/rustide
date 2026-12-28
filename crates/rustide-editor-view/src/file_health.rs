//! The file health indicator in the bottom bar, and the commands that go from one error or warning to the next (DIAG-061, DIAG-062).

use std::{fmt, rc::Rc};

use gpui::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId};
use rustide_language::{Diagnostic, DiagnosticSeverity, DocumentDiagnostics};
use rustide_text::{ByteOffset, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, Setting, StatusMessage, TooltipView, icon, text_width, to_color, to_pixels};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    diagnostics::severity_name,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_navigation::NavigationReport,
    editor_view::PlaceToShow,
    followed_settings::EditorSwitch,
};

/// Goes to the next error or warning (DIAG-062).
const NEXT_ISSUE: CommandId = CommandId::new("edit.next-issue");

/// Goes to the previous error or warning (DIAG-062).
const PREVIOUS_ISSUE: CommandId = CommandId::new("edit.previous-issue");

/// Shows the Error List, as a click on the numbers does (DIAG-061).
const VIEW_ERROR_LIST: CommandId = CommandId::new("view.error-list");

/// Whether the bottom bar has the file health indicator (DIAG-061, EDITOR-045).
pub(crate) const SHOW_FILE_HEALTH_INDICATOR: Setting<bool> = Setting {
    name: "editor.show-file-health-indicator",
    default: true,
    description: "Whether the bottom bar of an editor tells how many errors and warnings the file has, with arrows that go from one to the next.",
};

/// What the indicator says about a file without errors and warnings.
const NO_ISSUES: &str = "No issues found";

/// What the tooltip says when diagnostics were left out (DIAG-042).
const HAS_MORE: &str = "More was found than Rustide keeps, so a number with a + can be higher.";

/// The number that the indicator always has room for, so that the bar beside it stays where it is while numbers change.
const COUNT_WITH_ROOM: &str = "99";

/// Which way to go from the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IssueDirection {
    /// To the end of the text, and from there to its beginning.
    Next,
    /// To the beginning of the text, and from there to its end.
    Previous,
}

/// The error or warning that was gone to last. It is marked in the indicator until the caret moves on or the text changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReachedIssue {
    /// How bad it is.
    severity: DiagnosticSeverity,
    /// Where it begins.
    place: ByteOffset,
    /// The version of the text.
    version: TextVersion,
}

/// How many errors or warnings are known of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IssueCount {
    /// Their number.
    number: usize,
    /// Whether some can have been left out (DIAG-042).
    can_be_higher: bool,
}

impl IssueCount {
    /// Returns it with `noun` behind it, such as "2 errors" or "1000+ errors".
    fn in_words(self, noun: &str) -> String {
        if self.can_be_higher { format!("{self} {noun}s") } else { counted(self.number, noun) }
    }
}

impl fmt::Display for IssueCount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}{}", self.number, if self.can_be_higher { "+" } else { "" })
    }
}

/// What the indicator tells of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileHealth {
    /// How many errors it has.
    errors: IssueCount,
    /// How many warnings it has.
    warnings: IssueCount,
    /// How bad the one is that the caret was brought to.
    reached: Option<DiagnosticSeverity>,
}

impl FileHealth {
    /// Returns what is told of a file in which `found` is wrong. Of too many diagnostics the least bad ones are left out first (DIAG-042), so as long as
    /// something less bad is there, all errors or warnings are.
    fn new(found: &DocumentDiagnostics, reached: Option<DiagnosticSeverity>) -> Self {
        let count = |severity| found.diagnostics.iter().filter(|diagnostic| diagnostic.severity == severity).count();
        let (error_count, warning_count) = (count(DiagnosticSeverity::Error), count(DiagnosticSeverity::Warning));
        let has_more_warnings = found.omitted_count > 0 && count(DiagnosticSeverity::Message) == 0;
        Self {
            errors: IssueCount { number: error_count, can_be_higher: has_more_warnings && warning_count == 0 },
            warnings: IssueCount { number: warning_count, can_be_higher: has_more_warnings },
            reached,
        }
    }

    /// Returns whether the file is known to have neither errors nor warnings.
    const fn is_in_order(self) -> bool {
        self.errors.number == 0 && self.warnings.number == 0 && !self.warnings.can_be_higher
    }

    /// Returns what the tooltip of the numbers says.
    fn tooltip(self) -> String {
        let counts = format!("{} and {} in this file.", self.errors.in_words("error"), self.warnings.in_words("warning"));
        let more = if self.warnings.can_be_higher { format!("\n{HAS_MORE}") } else { String::new() };
        format!("{counts}{more}\nClick to see them in the Error List.")
    }

    /// Returns this for automation.
    fn state(self) -> Value {
        let mut state = json!({ "errorCount": self.errors.number, "warningCount": self.warnings.number, "reachedSeverity": self.reached.map(severity_name) });
        let incomplete: Vec<&str> =
            [("errors", self.errors), ("warnings", self.warnings)].into_iter().filter(|(_, count)| count.can_be_higher).map(|(name, _)| name).collect();
        if let Some(fields) = state.as_object_mut().filter(|_| !incomplete.is_empty()) {
            fields.insert("incompleteCounts".to_owned(), json!(incomplete));
        }
        state
    }
}

/// Registers the two commands. The setting is one of those that every editor follows.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_file_health(app: &mut App) -> Result<(), CommandError> {
    let commands = [
        (NEXT_ISSUE, "Go To Next Issue in File", "Alt+PgDn", IssueDirection::Next),
        (PREVIOUS_ISSUE, "Go To Previous Issue in File", "Alt+PgUp", IssueDirection::Previous),
    ];
    for (id, label, shortcut, direction) in commands {
        let command = Command::new(id, label).with_parameters(PATH_PARAMETERS).with_shortcut(shortcut).with_shortcut_context(KEY_CONTEXT);
        CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
        let go = move |view: &mut EditorView, context: &mut Context<'_, EditorView>| view.go_to_issue(direction, context);
        CommandDispatcher::register(app, command, Some(Rc::new(move |arguments, run_app| target_editor(arguments.get("path"), run_app)?.update(run_app, go))))?;
    }
    Ok(())
}

impl EditorView {
    /// Puts the caret at the beginning of the error or warning that comes first in `direction`, or says in the status bar that there is none (DIAG-062).
    ///
    /// # Errors
    ///
    /// Returns that the text is not open yet.
    fn go_to_issue(&mut self, direction: IssueDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        let model = self.model().ok_or("The document is not open yet.")?;
        let Some(found) = model.diagnostics() else {
            StatusMessage::set(context, "It is not known yet whether this file has errors or warnings.");
            return Ok(());
        };
        let Some((place, severity)) = issue_from(&found.diagnostics, model.selection().head, direction) else {
            StatusMessage::set(context, "This file has no errors or warnings to go to.");
            return Ok(());
        };
        let position = model.snapshot().position_of(place);
        self.diagnostics.reached = Some(ReachedIssue { severity, place, version: model.version() });
        self.go_to_place(position..position, PlaceToShow::CaretInMiddle, NavigationReport::MovementsAndEdits, context);
        Ok(())
    }

    /// Returns what the indicator tells, or `None` while there is none: before the first answer, while the setting is off, and in an editor between the lines
    /// of another one, which has no zoom box beside it either.
    fn file_health(&self) -> Option<FileHealth> {
        if self.embedding.is_between_lines() || !self.followed_settings.is_on(EditorSwitch::ShowFileHealthIndicator) {
            return None;
        }
        let model = self.model()?;
        let found = model.diagnostics()?;
        let is_there = |reached: &ReachedIssue| reached.version == model.version() && reached.place == model.selection().head;
        Some(FileHealth::new(found, self.diagnostics.reached.filter(is_there).map(|reached| reached.severity)))
    }

    /// Returns what the indicator tells for automation, or `null` while there is none. `incompleteCounts` names the numbers that can be too small, when there
    /// are such.
    pub(crate) fn file_health_state(&self) -> Value {
        self.file_health().map_or(Value::Null, FileHealth::state)
    }

    /// Returns how wide the indicator is at least, with the gap beside it: none while there is no indicator. It depends on no number.
    pub(crate) fn file_health_room(&self, theme: &Theme, window: &Window) -> f32 {
        if self.file_health().is_none() { 0.0 } else { least_width(theme, window) + theme.metrics.editor_bottom_bar_gap.get() }
    }

    /// Returns the indicator (DIAG-061), or `None` while there is none or the bar is too narrow for it.
    pub(crate) fn render_file_health(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        let health = self.file_health().filter(|_| self.bottom_bar_room >= 0.0)?;
        let indicator = div()
            .debug_selector(|| "editor-file-health".to_owned())
            .flex_none()
            .min_w(px(least_width(theme, window)))
            .h_full()
            .flex()
            .items_center()
            .gap(to_pixels(theme.metrics.editor_bottom_bar_item_padding));
        let shown = if health.is_in_order() {
            indicator.child(icon("test-passed", window)).child(NO_ISSUES)
        } else {
            let path: SharedString = self.file_path().to_string_lossy().into_owned().into();
            indicator
                .child(render_count(DiagnosticSeverity::Error, health, theme, window))
                .child(render_count(DiagnosticSeverity::Warning, health, theme, window))
                .child(render_arrow(IssueDirection::Previous, path.clone(), theme, window))
                .child(render_arrow(IssueDirection::Next, path, theme, window))
                .child(div().h(to_pixels(theme.metrics.icon_size)).border_l_1().border_color(to_color(theme.colors.separator)))
        };
        Some(shown.into_any_element())
    }
}

/// Returns the glyph of `severity` with the number of those in the file, framed while the caret stands at one that it was brought to. A click shows the Error
/// List.
fn render_count(severity: DiagnosticSeverity, health: FileHealth, theme: &Theme, window: &Window) -> AnyElement {
    let is_error = severity == DiagnosticSeverity::Error;
    let (id, glyph, count) = if is_error { ("editor-error-count", "error", health.errors) } else { ("editor-warning-count", "warning", health.warnings) };
    let run = |app: &mut App| {
        let outcome = CommandDispatcher::run(VIEW_ERROR_LIST, &CommandArguments::default(), app);
        tracing::debug!(?outcome, "the numbers of the file health indicator were clicked");
    };
    render_box(id, health.tooltip(), health.reached == Some(severity), run, theme).child(icon(glyph, window)).child(count.to_string()).into_any_element()
}

/// Returns the arrow that goes to the next issue in `direction` in the document at `path`.
fn render_arrow(direction: IssueDirection, path: SharedString, theme: &Theme, window: &Window) -> AnyElement {
    let (id, glyph, command, tooltip) = match direction {
        IssueDirection::Next => ("editor-next-issue", "next-difference", NEXT_ISSUE, "Go to the next error or warning (Alt+PgDn)"),
        IssueDirection::Previous => ("editor-previous-issue", "previous-difference", PREVIOUS_ISSUE, "Go to the previous error or warning (Alt+PgUp)"),
    };
    let run = move |app: &mut App| {
        let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("path", path.clone()), app);
        tracing::debug!(?outcome, "an arrow of the file health indicator was clicked");
    };
    render_box(id, tooltip, false, run, theme).child(icon(glyph, window)).into_any_element()
}

/// Returns a part of the indicator with room for a border, which it has while it `is_framed` or the pointer is on it. A click calls `run`.
fn render_box(id: &'static str, tooltip: impl Into<SharedString>, is_framed: bool, run: impl Fn(&mut App) + 'static, theme: &Theme) -> Stateful<Div> {
    let colors = &theme.colors;
    let (highlight, highlight_border) = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
    let (fill, border) = if is_framed { (colors.toolbar_checked_fill, colors.accent) } else { (colors.editor_bottom_bar, colors.editor_bottom_bar) };
    div()
        .id(id)
        .debug_selector(move || id.to_owned())
        .flex_none()
        .flex()
        .items_center()
        .gap(to_pixels(theme.metrics.editor_bottom_bar_item_padding))
        .px(to_pixels(theme.metrics.editor_bottom_bar_item_padding))
        .border_1()
        .border_color(to_color(border))
        .bg(to_color(fill))
        .when(!is_framed, |part| part.hover(|style| style.bg(highlight).border_color(highlight_border)))
        .tooltip(TooltipView::builder(tooltip))
        // The keyboard stays in the text.
        .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
        .on_click(move |_, _, app| run(app))
}

/// Returns the least width of the indicator, in which both of its looks fit while no number has more digits than [`COUNT_WITH_ROOM`].
fn least_width(theme: &Theme, window: &Window) -> f32 {
    let metrics = &theme.metrics;
    let (icon_width, padding) = (metrics.icon_size.get(), metrics.editor_bottom_bar_item_padding.get());
    let text = |text: &str| f32::from(text_width(window, theme, text));
    let arrow = icon_width + 2.0 * (padding + 1.0);
    let count = arrow + padding + text(COUNT_WITH_ROOM);
    let with_issues = 2.0 * count + 2.0 * arrow + 4.0 * padding + 1.0;
    with_issues.max(icon_width + padding + text(NO_ISSUES))
}

/// Returns `count` with `noun` behind it, such as "2 errors".
fn counted(count: usize, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

/// Returns where the first error or warning of `diagnostics`, which are in the order of the text, begins that is in `direction` from `caret`, and how bad the
/// worst one there is. Behind the last one comes the first (DIAG-062). `None` when there is neither.
fn issue_from(diagnostics: &[Diagnostic], caret: ByteOffset, direction: IssueDirection) -> Option<(ByteOffset, DiagnosticSeverity)> {
    let issues = || diagnostics.iter().filter(|diagnostic| diagnostic.severity != DiagnosticSeverity::Message);
    let mut places = issues().map(|issue| issue.range.start);
    let place = match direction {
        IssueDirection::Next => places.find(|place| *place > caret).or_else(|| issues().next().map(|issue| issue.range.start)),
        IssueDirection::Previous => places.rfind(|place| *place < caret).or_else(|| issues().next_back().map(|issue| issue.range.start)),
    }?;
    let severity = issues().filter(|issue| issue.range.start == place).map(|issue| issue.severity).min()?;
    Some((place, severity))
}

#[cfg(test)]
#[path = "../tests/unit/file_health.rs"]
mod tests;
