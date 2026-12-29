//! A link that runs a command.

use gpui::{App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled, div};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, to_color};

use crate::profiler_commands::run_later;

/// Returns `text` as a link that runs `command` with `arguments`. Its id is that of the command with `ending` behind it. It is red while the command is not
/// implemented (AGENTS.md rule 30).
pub(crate) fn command_link(command: CommandId, ending: &str, text: &str, arguments: CommandArguments, theme: &Theme, app: &App) -> Stateful<Div> {
    let colors = &theme.colors;
    let color = if CommandDispatcher::is_implemented(app, command) { colors.link_text } else { colors.not_implemented_text };
    let id = SharedString::from(format!("{command}-{ending}"));
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .truncate()
        .text_color(to_color(color))
        .hover(Styled::underline)
        .on_click(move |_, _, click_app| {
            click_app.stop_propagation();
            run_later(command, arguments.clone(), click_app);
        })
        .child(text.to_owned())
}
