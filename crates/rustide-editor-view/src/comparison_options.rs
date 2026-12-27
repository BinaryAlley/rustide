//! The options of a comparison that are switched on and off in the menu of its gear (COMPARE-004, COMPARE-043, COMPARE-090): the [`ComparisonOptions`] type.

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, MenuCommandRow, MenuItem};
use rustide_text::WhiteSpaceAtEnds;
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};

use crate::{
    comparison_access::after_look,
    comparison_document::{enable_in_comparison, shown_comparison},
    comparison_moving::in_comparison,
    comparison_overview::SHOW_OVERVIEW_MARGIN,
};

/// Whether white space at the start and the end of lines is ignored.
const IGNORE_TRIM_WHITESPACE: Setting<bool> = Setting {
    name: "comparison.ignore-trim-whitespace",
    default: true,
    description: "Whether a comparison takes lines for equal that differ only in white space at their start or end.",
};

/// Compares lines with or without the white space at their ends (COMPARE-004).
pub(crate) const TOGGLE_IGNORE_TRIM_WHITESPACE: CommandId = CommandId::new("comparison.toggle-ignore-trim-whitespace");

/// Whether both texts are scrolled together.
const SYNCHRONIZE_VIEWS: Setting<bool> = Setting {
    name: "comparison.synchronize-views",
    default: true,
    description: "Whether both sides of a comparison show the same rows, whichever is scrolled.",
};

/// Lets each text scroll by itself, or both together (COMPARE-043).
const TOGGLE_SYNCHRONIZED_VIEWS: CommandId = CommandId::new("comparison.toggle-synchronized-views");

/// Whether the buttons that act on a difference are shown over the text.
const SHOW_STAGING_CONTROLS: Setting<bool> = Setting {
    name: "comparison.show-staging-controls",
    default: true,
    description: "Whether pointing at a difference in a comparison shows the buttons that stage, unstage and undo it.",
};

/// Shows or hides those buttons (COMPARE-084).
pub(crate) const TOGGLE_STAGING_CONTROLS: CommandId = CommandId::new("comparison.toggle-staging-controls");

/// The icon of [`TOGGLE_STAGING_CONTROLS`], a square with a slash (COMPARE-020).
pub(crate) const STAGING_CONTROLS_ICON: &str = "staging-controls";

/// What every comparison does as the settings say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComparisonOptions {
    /// Whether white space at the ends of lines counts.
    pub(crate) white_space: WhiteSpaceAtEnds,
    /// Whether both texts are scrolled together while they are beside each other.
    pub(crate) synchronizes_views: bool,
    /// Whether the buttons that act on a difference are shown over the text.
    pub(crate) shows_staging_controls: bool,
    /// Whether the overview margin is shown at the right edge (COMPARE-092).
    pub(crate) shows_overview_margin: bool,
}

impl ComparisonOptions {
    /// Returns the options as they are set now.
    pub(crate) fn now(app: &App) -> Self {
        let is_ignored = SettingsRegistry::get(app, &IGNORE_TRIM_WHITESPACE);
        let white_space = if is_ignored { WhiteSpaceAtEnds::Ignored } else { WhiteSpaceAtEnds::Counted };
        Self {
            white_space,
            synchronizes_views: SettingsRegistry::get(app, &SYNCHRONIZE_VIEWS),
            shows_staging_controls: SettingsRegistry::get(app, &SHOW_STAGING_CONTROLS),
            shows_overview_margin: SettingsRegistry::get(app, &SHOW_OVERVIEW_MARGIN),
        }
    }

    /// Returns whether white space at the ends of lines is ignored.
    pub(crate) fn ignores_white_space(self) -> bool {
        self.white_space == WhiteSpaceAtEnds::Ignored
    }
}

/// Returns the rows of the options in the menu of the gear, each with a mark when it is on (COMPARE-021).
pub(crate) fn option_rows(app: &App) -> [MenuItem; 2] {
    let options = ComparisonOptions::now(app);
    [(TOGGLE_IGNORE_TRIM_WHITESPACE, options.ignores_white_space()), (TOGGLE_SYNCHRONIZED_VIEWS, options.synchronizes_views)]
        .map(|(id, is_on)| MenuItem::CommandRow(MenuCommandRow::new(id).with_check_mark(is_on)))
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
    register_switch(app, synchronize, &SYNCHRONIZE_VIEWS)?;
    let controls = Command::new(TOGGLE_STAGING_CONTROLS, "Show Staging Controls").with_icon(STAGING_CONTROLS_ICON);
    register_switch(app, controls, &SHOW_STAGING_CONTROLS)
}

/// Registers `setting` and `command`, which switches it on or off.
fn register_switch(app: &mut App, command: Command, setting: &'static Setting<bool>) -> Result<(), CommandError> {
    SettingsRegistry::register(app, setting).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let id = command.id;
    let switch = after_look(
        shown_comparison,
        |_, _| Ok(()),
        move |_, run_app| {
            let is_on = SettingsRegistry::get(run_app, setting);
            SettingsRegistry::set(run_app, setting, !is_on);
            Ok(())
        },
    );
    CommandDispatcher::register_maybe_starting(app, in_comparison(command), switch)?;
    enable_in_comparison(app, id, |_, _| true);
    Ok(())
}
