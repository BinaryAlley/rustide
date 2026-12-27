//! The modes of a comparison and the menu of its gear (COMPARE-021, COMPARE-052 to COMPARE-056): the [`ComparisonMode`] type and what choosing one does.

use std::mem;

use gpui::{App, Context, Window, point, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_editor::RowArrangement;
use rustide_text::{ComparedSide, TextPosition};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry, ToolbarButtonBounds};

use crate::{
    ComparisonDocument, EditorView,
    comparison_access::after_look,
    comparison_document::{active_comparison, enable_in_comparison, shown_comparison},
    comparison_moving::{in_comparison, line_beside},
    comparison_options::{ComparisonOptions, option_rows, register_options},
    comparison_overview::SHOW_OVERVIEW_MARGIN,
};

/// How every comparison shows its texts (COMPARE-090).
pub(crate) const VIEW_MODE: Setting<ComparisonMode> = Setting {
    name: "comparison.view-mode",
    default: ComparisonMode::SideBySide,
    description: "How a comparison shows its texts: sideBySide, inline for both in one editor, leftOnly or rightOnly.",
};

/// How a comparison marks what differs (COMPARE-091).
pub(crate) const DISPLAY_MODE: Setting<DifferenceDisplay> = Setting {
    name: "comparison.display-mode",
    default: DifferenceDisplay::WholeLine,
    description: "How a comparison marks what differs: wholeLine fills lines to the edge of the view, codeContour to their last character, blockOutline draws \
                  boxes without a fill, and mixedOutline boxes for lines and fills for words.",
};

/// Shows the texts in the mode that it is given.
const SET_VIEW_MODE: CommandId = CommandId::new("comparison.set-view-mode");

/// The input of [`SET_VIEW_MODE`].
const MODE_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "mode",
    description: "How the texts are shown: sideBySide, inline, leftOnly or rightOnly.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Opens the menu of the gear.
pub(crate) const SHOW_OPTIONS: CommandId = CommandId::new("comparison.show-options");

/// The commands of the modes, each with its label and its key, in the order of the menu.
const MODE_COMMANDS: [(CommandId, &str, &str, ComparisonMode); 4] = [
    (CommandId::new("comparison.show-inline"), "Inline Mode", "Ctrl+\\, Ctrl+1", ComparisonMode::Inline),
    (CommandId::new("comparison.show-side-by-side"), "Side-By-Side Mode", "Ctrl+\\, Ctrl+2", ComparisonMode::SideBySide),
    (CommandId::new("comparison.show-left-only"), "Left File Only", "Ctrl+\\, Ctrl+3", ComparisonMode::LeftOnly),
    (CommandId::new("comparison.show-right-only"), "Right File Only", "Ctrl+\\, Ctrl+4", ComparisonMode::RightOnly),
];

/// The menu of the gear in the upper line.
#[derive(Debug, Default)]
pub(crate) struct OptionsMenu {
    /// Where the gear was drawn last.
    pub(crate) gear: ToolbarButtonBounds,
    /// Whether the menu is to open with the next drawing.
    is_wanted: bool,
}

/// How a comparison shows its two texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ComparisonMode {
    /// Beside each other.
    #[default]
    SideBySide,
    /// Both in one editor, the removed lines above the added ones.
    Inline,
    /// The left text alone.
    LeftOnly,
    /// The right text alone.
    RightOnly,
}

/// How a comparison marks lines and words that differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DifferenceDisplay {
    /// Lines are filled over the width of the view, and words are filled boxes.
    #[default]
    WholeLine,
    /// Lines are filled to their last character.
    CodeContour,
    /// Lines and words are boxes without a fill.
    BlockOutline,
    /// Lines are boxes without a fill, and words are filled.
    MixedOutline,
}

impl ComparisonMode {
    /// Every mode.
    const ALL: [Self; 4] = [Self::SideBySide, Self::Inline, Self::LeftOnly, Self::RightOnly];

    /// Returns what the mode is called in the state, the setting and the arguments of commands.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::SideBySide => "sideBySide",
            Self::Inline => "inline",
            Self::LeftOnly => "leftOnly",
            Self::RightOnly => "rightOnly",
        }
    }

    /// Returns the side whose text is shown alone, if one is.
    pub(crate) const fn only_side(self) -> Option<ComparedSide> {
        match self {
            Self::SideBySide | Self::Inline => None,
            Self::LeftOnly => Some(ComparedSide::Left),
            Self::RightOnly => Some(ComparedSide::Right),
        }
    }

    /// Returns how the rows of the texts are arranged.
    pub(crate) const fn arrangement(self) -> RowArrangement {
        match self {
            Self::SideBySide => RowArrangement::Beside,
            Self::Inline => RowArrangement::Joined,
            Self::LeftOnly | Self::RightOnly => RowArrangement::Alone,
        }
    }
}

impl ComparisonDocument {
    /// Follows the settings of comparisons, which take effect at once (COMPARE-093).
    pub(crate) fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let display = SettingsRegistry::get(context, &DISPLAY_MODE);
        if mem::replace(&mut self.display, display) != display {
            for side in [ComparedSide::Left, ComparedSide::Right] {
                self.editor(side).update(context, |_, editor_context| editor_context.notify());
            }
        }
        let options = ComparisonOptions::now(context);
        let is_joined_again = options.synchronizes_views && !self.options.synchronizes_views;
        if mem::replace(&mut self.options, options) != options {
            context.notify();
        }
        if is_joined_again {
            self.bring_together(self.keyboard_side(), context);
        }
        self.compare(context);
        self.follow_mode(context);
    }

    /// Shows the texts in the mode that the setting says, when that is another one now. The line of the caret stays where it is on the screen when it is in
    /// view, and otherwise the row at the top. A caret in a text that is not shown any more goes to the line beside it (COMPARE-052, COMPARE-056).
    fn follow_mode(&mut self, context: &mut Context<'_, Self>) {
        let mode = SettingsRegistry::get(context, &VIEW_MODE);
        if mode == self.mode {
            return;
        }
        let from = self.keyboard_side();
        let to = mode.only_side().unwrap_or(from);
        let kept = self.editor(from).read(context).line_to_keep().filter(|_| self.editor(from).read(context).scroll_top > 0.0);
        let comparison = self.comparison(context);
        let beside = |line| if to == from { line } else { comparison.as_ref().map_or(line, |known| line_beside(known, from, line)) };
        self.mode = mode;
        if to != from {
            let caret = self.editor(from).read(context).model().map(|model| model.snapshot().position_of(model.selection().head));
            if let Some(position) = caret {
                self.move_caret(to, TextPosition { line: beside(position.line), ..position }, context);
            }
            self.give_keyboard(to);
        }
        self.arrange_rows(context);
        self.editor(to).clone().update(context, |view, editor_context| {
            match kept {
                Some((line, below_top)) => view.keep_line_at(beside(line), below_top),
                None => view.scroll_to(0.0, view.scroll_left),
            }
            editor_context.notify();
        });
        self.bring_together(to, context);
        self.follow_joined_selection(to, context);
        context.notify();
    }

    /// Opens the menu of the gear below it, once the tab is drawn (COMPARE-021).
    pub(crate) fn open_wanted_options(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if !mem::take(&mut self.options_menu.is_wanted) {
            return;
        }
        let position = self.options_menu.gear.get().map_or_else(|| point(px(0.0), px(0.0)), |gear| point(gear.left(), gear.bottom()));
        self.editor(self.keyboard_side())
            .clone()
            .update(context, |_, editor_context| EditorView::defer_open_context_menu(comparison_options_menu, position, window, editor_context));
    }
}

/// Returns the rows of the menu of the gear in the upper line of a comparison (COMPARE-021).
pub fn comparison_options_menu(app: &App) -> Vec<MenuItem> {
    let chosen = SettingsRegistry::get(app, &VIEW_MODE);
    let modes = MODE_COMMANDS.into_iter().map(|(id, _, _, mode)| MenuItem::CommandRow(MenuCommandRow::new(id).with_check_mark(mode == chosen)));
    modes.chain([MenuItem::Separator]).chain(option_rows(app)).collect()
}

/// Registers the settings that every comparison follows.
fn register_settings(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &VIEW_MODE)
        .and_then(|()| SettingsRegistry::register(app, &DISPLAY_MODE))
        .and_then(|()| SettingsRegistry::register(app, &SHOW_OVERVIEW_MARGIN))
        .map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

/// Registers the settings of comparisons, the commands that choose a mode, and the options.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_modes(app: &mut App) -> Result<(), CommandError> {
    register_settings(app)?;
    let check = |arguments: &CommandArguments, _: &App| wanted_mode(arguments).map(drop);
    let set = after_look(shown_comparison, check, |arguments, run_app| {
        SettingsRegistry::set(run_app, &VIEW_MODE, wanted_mode(arguments)?);
        Ok(())
    });
    CommandDispatcher::register_maybe_starting(app, in_comparison(Command::new(SET_VIEW_MODE, "Set Comparison Mode").with_parameters(MODE_PARAMETERS)), set)?;
    enable_in_comparison(app, SET_VIEW_MODE, |_, _| true);
    for (id, label, shortcut, mode) in MODE_COMMANDS {
        let choose = after_look(
            shown_comparison,
            |_, _| Ok(()),
            move |_, run_app| {
                SettingsRegistry::set(run_app, &VIEW_MODE, mode);
                Ok(())
            },
        );
        CommandDispatcher::register_maybe_starting(app, in_comparison(Command::new(id, label).with_shortcut(shortcut)), choose)?;
        enable_in_comparison(app, id, |_, _| true);
    }
    let show = after_look(
        shown_comparison,
        |_, _| Ok(()),
        |_, run_app| {
            active_comparison(run_app)?.update(run_app, |view, context| {
                view.options_menu.is_wanted = true;
                context.notify();
            });
            Ok(())
        },
    );
    CommandDispatcher::register_maybe_starting(app, in_comparison(Command::new(SHOW_OPTIONS, "Comparison Options").with_icon("gear")), show)?;
    enable_in_comparison(app, SHOW_OPTIONS, |_, _| true);
    register_options(app)
}

/// Returns the mode that `arguments` name.
///
/// # Errors
///
/// Returns that they name none.
fn wanted_mode(arguments: &CommandArguments) -> Result<ComparisonMode, String> {
    let name = arguments.get("mode").unwrap_or_default();
    let mode = ComparisonMode::ALL.into_iter().find(|mode| mode.name() == name);
    mode.ok_or_else(|| format!("A comparison is shown as sideBySide, inline, leftOnly or rightOnly, not as \"{name}\"."))
}
