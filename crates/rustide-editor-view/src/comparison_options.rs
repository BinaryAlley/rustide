//! The options of a comparison that are switched on and off in the menu of its gear (COMPARE-004, COMPARE-043, COMPARE-090): the [`ComparisonOptions`] type.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, MenuCommandRow, MenuItem};
use rustide_text::WhiteSpaceAtEnds;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};

use crate::{comparison_document::enable_in_comparison, comparison_moving::in_comparison};

/// Whether white space at the start and the end of lines is ignored.
const IGNORE_TRIM_WHITESPACE: Setting<bool> = Setting {
    name: "comparison.ignore-trim-whitespace",
    default: true,
    description: "Whether a comparison takes lines for equal that differ only in white space at their start or end.",
};

/// Compares lines with or without the white space at their ends (COMPARE-004).
pub(crate) const TOGGLE_IGNORE_TRIM_WHITESPACE: CommandId = CommandId::new("comparison.toggle-ignore-trim-whitespace");

/// Lets each text scroll by itself, which is not built yet (COMPARE-043).
const TOGGLE_SYNCHRONIZED_VIEWS: CommandId = CommandId::new("comparison.toggle-synchronized-views");

/// What every comparison does as the settings say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComparisonOptions {
    /// Whether white space at the ends of lines counts.
    pub(crate) white_space: WhiteSpaceAtEnds,
}

impl ComparisonOptions {
    /// Returns the options as they are set now.
    pub(crate) fn now(app: &App) -> Self {
        let is_ignored = SettingsRegistry::get(app, &IGNORE_TRIM_WHITESPACE);
        Self { white_space: if is_ignored { WhiteSpaceAtEnds::Ignored } else { WhiteSpaceAtEnds::Counted } }
    }

    /// Returns whether white space at the ends of lines is ignored.
    pub(crate) fn ignores_white_space(self) -> bool {
        self.white_space == WhiteSpaceAtEnds::Ignored
    }
}

/// Returns the rows of the options in the menu of the gear, each with a mark when it is on (COMPARE-021).
pub(crate) fn option_rows(app: &App) -> [MenuItem; 2] {
    let ignores = MenuCommandRow::new(TOGGLE_IGNORE_TRIM_WHITESPACE).with_check_mark(ComparisonOptions::now(app).ignores_white_space());
    [MenuItem::CommandRow(ignores), MenuItem::Command(TOGGLE_SYNCHRONIZED_VIEWS)]
}

/// Registers the options with the commands that switch them.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_options(app: &mut App) -> Result<(), CommandError> {
    let ignore = Command::new(TOGGLE_IGNORE_TRIM_WHITESPACE, "Ignore Trim Whitespace").with_shortcut("Ctrl+\\, Ctrl+Space");
    register_switch(app, ignore, &IGNORE_TRIM_WHITESPACE)?;
    let synchronize = Command::new(TOGGLE_SYNCHRONIZED_VIEWS, "Auto-Synchronize Views").with_shortcut("Ctrl+\\, Ctrl+Down Arrow");
    CommandDispatcher::register_placeholder(app, in_comparison(synchronize))
}

/// Registers `setting` and `command`, which switches it on or off.
fn register_switch(app: &mut App, command: Command, setting: &'static Setting<bool>) -> Result<(), CommandError> {
    SettingsRegistry::register(app, setting).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let id = command.id;
    let switch = Rc::new(move |_: &CommandArguments, run_app: &mut App| {
        let is_on = SettingsRegistry::get(run_app, setting);
        SettingsRegistry::set(run_app, setting, !is_on);
        Ok(())
    });
    CommandDispatcher::register(app, in_comparison(command), Some(switch))?;
    enable_in_comparison(app, id, |_, _| true);
    Ok(())
}