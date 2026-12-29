//! The [`TextBar`] type: a bar above the text of a document with which a feature says something of the file (MERGEEDITOR-005).

use std::{path::Path, rc::Rc};

use gpui::{
    AnyElement, App, Global, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, ToolbarButton, icon, to_color, to_pixels};
use serde_json::{Value, json};

use crate::EditorView;

/// A bar above the text of a document: one sentence, a link and a cross.
///
/// # The contract
///
/// A feature registers a [`TextBarSource`] with [`register_text_bar`]. The source is asked in each frame of every document in the text editor, so it answers
/// from what is in memory and looks through nothing long, and it reads no editor. The link and the cross run the commands that the bar names. The bar stays
/// until its source returns none, so the command of the cross tells the source to do that.
///
/// The feature gets in return: the bar is drawn above the navigation bar, and the state of the editor has it among its `bars`. The texts of a comparison or of
/// another tab of a feature, and an editor between lines, have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBar {
    /// What tests and agents know the bar as.
    pub name: &'static str,
    /// What it says.
    pub sentence: SharedString,
    /// The text of the link.
    pub link: SharedString,
    /// What the link runs.
    pub link_command: (CommandId, CommandArguments),
    /// What the cross runs.
    pub close_command: (CommandId, CommandArguments),
}

/// Returns the bar above the text of the file at a path, if there is something to say of it.
pub type TextBarSource = Rc<dyn Fn(&Path, &App) -> Option<TextBar>>;

/// The registered sources, in the order they were registered.
#[derive(Default)]
struct TextBars(Vec<TextBarSource>);

impl Global for TextBars {}

/// Shows the bars of `source` above the documents that it has one for, below those of the sources before it.
pub fn register_text_bar(app: &mut App, source: TextBarSource) {
    app.default_global::<TextBars>().0.push(source);
}

impl TextBar {
    /// Returns the bar as state.
    fn state(&self) -> Value {
        let run = |(command, arguments): &(CommandId, CommandArguments)| {
            let given: serde_json::Map<String, Value> = arguments.names().map(|name| (name.to_owned(), json!(arguments.get(name)))).collect();
            json!({ "command": command.as_str(), "arguments": given })
        };
        json!({ "name": self.name, "text": self.sentence.as_ref(), "link": self.link.as_ref(), "linkRuns": run(&self.link_command), "closeRuns": run(&self.close_command) })
    }

    /// Draws the bar.
    fn render(self, theme: &Theme, window: &Window) -> AnyElement {
        let Self { name, sentence, link, link_command: (command, arguments), close_command: (close, close_arguments) } = self;
        let gap = to_pixels(theme.metrics.merge_inset);
        div()
            .debug_selector(move || format!("text-bar-{name}"))
            .flex_none()
            .h(to_pixels(theme.metrics.merge_conflict_bar_height))
            .px(gap)
            .flex()
            .items_center()
            .gap(gap)
            .overflow_hidden()
            .bg(to_color(theme.colors.merge_conflict_bar))
            .text_color(to_color(theme.colors.text_primary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .child(div().flex_none().child(icon("message", window)))
            .child(div().min_w_0().truncate().child(sentence))
            .child(
                div()
                    .id(name)
                    .debug_selector(move || format!("text-bar-{name}-link"))
                    .flex_none()
                    .cursor_pointer()
                    .text_color(to_color(theme.colors.link_text))
                    .hover(|style| style.underline())
                    .on_click(move |_, _, app| {
                        let outcome = CommandDispatcher::run(command, &arguments, app);
                        tracing::debug!(%command, ?outcome, "the link of a bar above a text was clicked");
                    })
                    .child(link),
            )
            .child(div().flex_1())
            .child(ToolbarButton::new(close, "close", "Close").with_arguments(close_arguments).keeping_focus())
            .into_any_element()
    }
}

impl EditorView {
    /// Returns the bars above the text. Only a document has some, and not a text that stands for something else.
    fn text_bars(&self, app: &App) -> Vec<TextBar> {
        if self.look_in_tab.is_some() || self.embedding.is_inside() || self.embedding.compared_role().is_some() {
            return Vec::new();
        }
        let sources = app.try_global::<TextBars>().map_or(&[][..], |bars| bars.0.as_slice());
        sources.iter().filter_map(|source| source(self.file_path(), app)).collect()
    }

    /// Returns the bars above the text as state.
    pub(crate) fn text_bars_state(&self, app: &App) -> Value {
        self.text_bars(app).iter().map(TextBar::state).collect()
    }

    /// Draws the bars above the text.
    pub(crate) fn render_text_bars(&self, theme: &Theme, window: &Window, app: &App) -> Vec<AnyElement> {
        self.text_bars(app).into_iter().map(|bar| bar.render(theme, window)).collect()
    }
}
