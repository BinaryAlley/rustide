//! The [`DetailLine`] type: a line of the details as it is drawn, selected and copied (TESTEXP-050).

use gpui::{
    AnyElement, App, ClickEvent, Div, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextLayout, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, DRAG_THRESHOLD, LineSelection, editor_font, icon, to_color};

use crate::test_commands::{GO_TO_STACK_ENTRY, GO_TO_TEST};

/// The debug selector of the link to the source of the test, which only tests use.
const SOURCE_LINK: &str = "test-explorer-details-source";

/// The identifier of a line of the stack trace that is a link, and the start of its debug selector, which ends in the line's place among the lines shown.
const STACK_ENTRY_LINK: &str = "test-explorer-details-stack-entry";

/// What a text of the details is, which says how it is drawn and what a click on it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailTextKind {
    /// A label or a name.
    Plain,
    /// A heading, bold.
    Heading,
    /// A number or a duration, bold in the editor's font (TESTEXP-053).
    Number,
    /// A note of Rustide's about what is shown.
    Note,
    /// A line of a text of the test framework, in the editor's font (TESTEXP-051).
    Code,
    /// The link to the source of the test (TESTEXP-051).
    SourceLink,
    /// A line of the stack trace that is a link, with its place among the lines shown (TESTEXP-052).
    StackEntryLink(usize),
}

/// A text of the details that is drawn on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailText {
    /// The text.
    pub(crate) text: SharedString,
    /// What it is.
    pub(crate) kind: DetailTextKind,
}

/// A line of the details: an icon, if it has one, and texts side by side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DetailLine {
    /// The name of the icon before the texts.
    icon: Option<&'static str>,
    /// The texts.
    pub(crate) texts: Vec<DetailText>,
    /// Whether the line is as tall as a row of the list. The lines of a text and the notes are only as tall as their letters.
    is_row: bool,
}

impl DetailLine {
    /// Returns a line as tall as a row of the list with `icon` before `texts`.
    pub(crate) fn row<const COUNT: usize>(icon: Option<&'static str>, texts: [(SharedString, DetailTextKind); COUNT]) -> Self {
        Self { icon, texts: texts.into_iter().map(|(text, kind)| DetailText { text, kind }).collect(), is_row: true }
    }

    /// Returns a line with nothing but `text`, only as tall as its letters.
    pub(crate) fn text(text: SharedString, kind: DetailTextKind) -> Self {
        Self { icon: None, texts: vec![DetailText { text, kind }], is_row: false }
    }

    /// Returns `lines` as they are drawn, one below the other, with what `selection` selects of their texts filled, and where each text is drawn. The
    /// selection counts all texts of the lines from 0 on.
    pub(crate) fn render_all(lines: &[Self], selection: Option<LineSelection>, theme: &Theme, window: &Window, app: &mut App) -> (Div, Vec<TextLayout>) {
        let mut layouts = Vec::new();
        let mut content = div().flex().flex_col().p(px(theme.metrics.test_explorer_details_inset.get())).text_color(to_color(theme.colors.text_primary));
        for line in lines {
            let mut drawn = div().flex().flex_row().flex_none().whitespace_nowrap();
            if line.is_row {
                drawn = drawn.items_center().gap(px(theme.metrics.list_leading_icon_gap.get())).min_h(px(theme.metrics.list_row_height.get()));
            }
            drawn = drawn.children(line.icon.map(|name| icon(name, window)));
            for text in &line.texts {
                let range = selection.and_then(|selected| selected.range_in(layouts.len(), text.text.len())).map(|(range, _)| range);
                let fill = HighlightStyle { background_color: Some(to_color(theme.colors.selection_fill)), ..HighlightStyle::default() };
                let styled = StyledText::new(text.text.clone()).with_highlights(range.filter(|selected| !selected.is_empty()).map(|selected| (selected, fill)));
                layouts.push(styled.layout().clone());
                drawn = drawn.child(text.render(styled, theme, window, app));
            }
            content = content.child(drawn);
        }
        (content, layouts)
    }
}

impl DetailText {
    /// Returns the text as it is drawn, with `styled` as its letters.
    fn render(&self, styled: StyledText, theme: &Theme, window: &Window, app: &mut App) -> AnyElement {
        let plain = div().flex_none().child(styled);
        let in_code = |text: Div, code_app: &mut App| text.font(editor_font(&theme.fonts, window, code_app)).text_size(px(theme.fonts.editor_size.get()));
        match self.kind {
            DetailTextKind::Plain => plain.into_any_element(),
            DetailTextKind::Heading => plain.font_weight(FontWeight::BOLD).into_any_element(),
            DetailTextKind::Number => in_code(plain, app).font_weight(FontWeight::BOLD).into_any_element(),
            DetailTextKind::Note => plain.text_color(to_color(theme.colors.text_secondary)).into_any_element(),
            DetailTextKind::Code => in_code(plain, app).into_any_element(),
            DetailTextKind::SourceLink => plain
                .id(SOURCE_LINK)
                .debug_selector(|| SOURCE_LINK.to_owned())
                .cursor_pointer()
                .text_color(to_color(theme.colors.link_text))
                .on_click(|event, _, click_app| follow_link(event, GO_TO_TEST, CommandArguments::default(), click_app))
                .into_any_element(),
            DetailTextKind::StackEntryLink(entry) => in_code(plain, app)
                .id((STACK_ENTRY_LINK, entry))
                .debug_selector(move || format!("{STACK_ENTRY_LINK}-{entry}"))
                .cursor_pointer()
                .text_color(to_color(theme.colors.link_text))
                .on_click(move |event, _, click_app| {
                    follow_link(event, GO_TO_STACK_ENTRY, CommandArguments::default().with("entry", entry.to_string()), click_app);
                })
                .into_any_element(),
        }
    }
}

/// Runs `command` with `arguments` after the current update for the click `event` on a link, unless the mouse was dragged over the link, which selects its
/// text.
fn follow_link(event: &ClickEvent, command: CommandId, arguments: CommandArguments, app: &mut App) {
    if let ClickEvent::Mouse(click) = event {
        let moved = click.up.position - click.down.position;
        if moved.x.abs() >= px(DRAG_THRESHOLD) || moved.y.abs() >= px(DRAG_THRESHOLD) {
            return;
        }
    }
    app.defer(move |click_app| {
        let outcome = CommandDispatcher::run(command, &arguments, click_app);
        tracing::debug!(%command, ?outcome, "a link in the details of a test clicked");
    });
}
