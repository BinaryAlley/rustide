//! The settings that every open editor follows by itself: [`FollowedSettings`], and the [`EditorSwitch`]es in them (OPTEDITOR-001, OPTEDITOR-002).
//!
//! An editor reads them when it opens and again when a setting changes, and keeps them, so that drawing and typing ask a number that is at hand and never the
//! settings registry. The editors of a peek view and both panes of a split editor follow like every other one.
//!
//! - A setting that is on or off is an [`EditorSwitch`]: an entry there, in [`EditorSwitch::ALL`] and in [`EditorSwitch::setting`], and nothing more. It is
//!   registered and followed with the others, and what it changes asks [`FollowedSettings::is_on`].
//! - A setting with another kind of value, such as a number or a choice, is a field of [`FollowedSettings`], read in [`FollowedSettings::read`] and registered
//!   in [`register_followed_settings`].
//! - What must happen once when a setting changes, beyond drawing the editor again, is in [`EditorView::apply_followed_settings`], which also runs for each
//!   text that an editor opens.

use std::mem;

use gpui::{App, Context, Subscription};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{EditorModel, LineSpacing, RectangleEditing, TypingOverSelection};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{Setting, SettingsRegistry};

use crate::{
    EditorView,
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
    file_health::SHOW_FILE_HEALTH_INDICATOR,
    invisible_characters::{VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS, VIEW_WHITE_SPACE, VIEW_ZERO_WIDTH_CHARACTERS, shown_by},
    line_spacing::LINE_SPACING,
    marked_blocks::BoxStrip,
    overwrite_mode::SHOW_TYPING_MODE,
    scrolling_sensitivity::{ScrollingSensitivities, register_scrolling_sensitivities},
    selection_count::SHOW_SELECTION_COUNT,
    sticky_settings::{STICKY_SCROLL, StickySettings, register_sticky_settings},
};

/// Whether a double click selects a part of a name (EDITOR-060).
pub(crate) const SELECT_SUBWORD_ON_DOUBLE_CLICK: Setting<bool> = Setting {
    name: "editor.select-subword-on-double-click",
    default: false,
    description: "Whether a double click selects the part of the name under the pointer instead of the whole name.",
};

/// Whether Cut and Copy take the line of the caret when nothing is selected (EDITOR-071).
pub(crate) const CUT_OR_COPY_LINE_WITHOUT_SELECTION: Setting<bool> = Setting {
    name: "editor.cut-or-copy-line-without-selection",
    default: true,
    description: "Whether Cut and Copy take the line of the caret when nothing is selected.",
};

/// Whether changed lines are marked (EDITOR-007).
pub(crate) const TRACK_CHANGES: Setting<bool> =
    Setting { name: "editor.track-changes", default: true, description: "Whether changed lines are marked in the margin and in the scroll bar." };

/// Whether a quote or bracket typed over a selection goes around it (EDITOR-124).
pub(crate) const SURROUND_SELECTIONS: Setting<bool> = Setting {
    name: "editor.surround-selections",
    default: true,
    description: "Whether a quote or bracket typed over a selection is put around it with its closer.",
};

/// Whether the margin with the change marks is there (EDITOR-009).
pub(crate) const SELECTION_MARGIN: Setting<bool> = Setting {
    name: "editor.selection-margin",
    default: true,
    description: "Whether the margin between the line numbers and the text is there, which marks changed lines and selects lines.",
};

/// Whether the margin with the icons of breakpoints is there (EDITOR-003).
pub(crate) const INDICATOR_MARGIN: Setting<bool> = Setting {
    name: "editor.indicator-margin",
    default: true,
    description: "Whether the margin at the left edge of the editor is there, which shows breakpoints and the like.",
};

/// Whether selected text can be dragged to another place (TEXTDRAG-043, OPTEDITOR-001).
pub(crate) const DRAG_AND_DROP_TEXT_EDITING: Setting<bool> = Setting {
    name: "editor.drag-and-drop-text-editing",
    default: true,
    description: "Whether selected text can be dragged to another place with the mouse, and copied there with Ctrl.",
};

/// Whether the line of the caret has a box around it (EDITOR-032).
pub(crate) const HIGHLIGHT_CURRENT_LINE: Setting<bool> =
    Setting { name: "editor.highlight-current-line", default: true, description: "Whether the line of the caret has a box around it." };

/// Whether dashed lines join the beginning and the end of a block (EDITOR-020).
pub(crate) const SHOW_STRUCTURE_GUIDE_LINES: Setting<bool> =
    Setting { name: "editor.show-structure-guide-lines", default: true, description: "Whether dashed lines join the beginning and the end of a block." };

/// Whether the bottom bar tells about the place of the caret and about the file (EDITOR-041).
pub(crate) const SHOW_EDITING_CONTEXT: Setting<bool> = Setting {
    name: "editor.show-editing-context",
    default: true,
    description: "Whether the bottom bar of an editor tells about the place of the caret and about the file.",
};

/// Whether the bottom bar has the line and the character of the caret (EDITOR-046).
pub(crate) const SHOW_CARET_POSITION: Setting<bool> = Setting {
    name: "editor.show-caret-position",
    default: true,
    description: "Whether the line and the character of the caret are part of what the bottom bar tells.",
};

/// Whether the bottom bar has the kind of indentation (EDITOR-047).
pub(crate) const SHOW_INDENTATION: Setting<bool> = Setting {
    name: "editor.show-indentation",
    default: true,
    description: "Whether the kind of indentation, tabs or spaces, is part of what the bottom bar tells.",
};

/// Whether the bottom bar has the line endings (EDITOR-048).
pub(crate) const SHOW_LINE_ENDINGS: Setting<bool> =
    Setting { name: "editor.show-line-endings", default: true, description: "Whether the line endings of the file are part of what the bottom bar tells." };

/// Whether the bracket at the caret and its partner are marked (BRACKET-030).
pub(crate) const AUTOMATIC_DELIMITER_HIGHLIGHTING: Setting<bool> = Setting {
    name: "editor.automatic-delimiter-highlighting",
    default: true,
    description: "Whether a bracket and its partner are marked while the caret stands directly before the opening or behind the closing one.",
};

/// Whether brackets have a color for each level of nesting (BRACKET-030).
pub(crate) const BRACE_PAIR_COLORIZATION: Setting<bool> = Setting {
    name: "editor.brace-pair-colorization",
    default: false,
    description: "Whether parentheses, brackets and braces have a color by how deep they are nested, the same for both of a pair.",
};

/// Whether errors, warnings and messages have a wavy line under their text (DIAG-035).
pub(crate) const SHOW_ERROR_SQUIGGLES: Setting<bool> = Setting {
    name: "editor.show-error-squiggles",
    default: true,
    description: "Whether errors, warnings and messages have a wavy line under their text. They are found and told all the same while it is off.",
};

/// Whether the vertical scroll bar has marks of errors, warnings and messages (DIAG-060, OPTEDITOR-008).
pub(crate) const SHOW_ERRORS_IN_SCROLL_BAR: Setting<bool> = Setting {
    name: "editor.show-errors-in-scroll-bar",
    default: true,
    description: "Whether the vertical scroll bar has a mark for each line with an error, a warning or a message.",
};

/// Whether a file's own kind of indentation is used (EDITOR-143).
pub(crate) const ADAPTIVE_FORMATTING: Setting<bool> = Setting {
    name: "editor.adaptive-formatting",
    default: true,
    description: "Whether a file that is indented with tabs goes on with tabs. While it is off, every file is indented with spaces.",
};

/// Whether a rectangle is edited as one box (EDITOR-144).
pub(crate) const BOX_SELECTION: Setting<bool> = Setting {
    name: "editor.box-selection",
    default: false,
    description: "Whether a selected rectangle is one box, which is copied and pasted as a block and which an arrow key leaves, instead of a caret on each line.",
};

/// Whether the coding conventions of a project go before the editor's own settings (CONVENTION-001).
pub(crate) const FOLLOW_PROJECT_CODING_CONVENTIONS: Setting<bool> = Setting {
    name: "editor.follow-project-coding-conventions",
    default: true,
    description: "Whether what a project says in .editorconfig files about indentation, line breaks and saving goes before the editor's own settings.",
};

/// A setting that is on or off and that every open editor follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorSwitch {
    /// [`SELECT_SUBWORD_ON_DOUBLE_CLICK`].
    SelectSubwordOnDoubleClick,
    /// [`CUT_OR_COPY_LINE_WITHOUT_SELECTION`].
    CutOrCopyLineWithoutSelection,
    /// [`TRACK_CHANGES`].
    TrackChanges,
    /// [`SURROUND_SELECTIONS`].
    SurroundSelections,
    /// [`SELECTION_MARGIN`].
    SelectionMargin,
    /// [`INDICATOR_MARGIN`].
    IndicatorMargin,
    /// [`DRAG_AND_DROP_TEXT_EDITING`].
    DragAndDropTextEditing,
    /// [`HIGHLIGHT_CURRENT_LINE`].
    HighlightCurrentLine,
    /// [`SHOW_STRUCTURE_GUIDE_LINES`].
    ShowStructureGuideLines,
    /// [`SHOW_EDITING_CONTEXT`].
    ShowEditingContext,
    /// [`SHOW_CARET_POSITION`].
    ShowCaretPosition,
    /// [`SHOW_INDENTATION`].
    ShowIndentation,
    /// [`SHOW_LINE_ENDINGS`].
    ShowLineEndings,
    /// [`STICKY_SCROLL`].
    StickyScroll,
    /// [`SHOW_SELECTION_COUNT`].
    ShowSelectionCount,
    /// [`SHOW_TYPING_MODE`].
    ShowTypingMode,
    /// [`AUTOMATIC_DELIMITER_HIGHLIGHTING`].
    AutomaticDelimiterHighlighting,
    /// [`BRACE_PAIR_COLORIZATION`].
    BracePairColorization,
    /// [`VIEW_WHITE_SPACE`].
    ViewWhiteSpace,
    /// [`VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS`].
    ViewBidirectionalControlCharacters,
    /// [`VIEW_ZERO_WIDTH_CHARACTERS`].
    ViewZeroWidthCharacters,
    /// [`SHOW_ERROR_SQUIGGLES`].
    ShowErrorSquiggles,
    /// [`ADAPTIVE_FORMATTING`].
    AdaptiveFormatting,
    /// [`BOX_SELECTION`].
    BoxSelection,
    /// [`SHOW_FILE_HEALTH_INDICATOR`].
    ShowFileHealthIndicator,
    /// [`SHOW_ERRORS_IN_SCROLL_BAR`].
    ShowErrorsInScrollBar,
    /// [`FOLLOW_PROJECT_CODING_CONVENTIONS`].
    FollowProjectCodingConventions,
}

impl EditorSwitch {
    /// Every switch.
    const ALL: &[Self] = &[
        Self::SelectSubwordOnDoubleClick,
        Self::CutOrCopyLineWithoutSelection,
        Self::TrackChanges,
        Self::SurroundSelections,
        Self::SelectionMargin,
        Self::IndicatorMargin,
        Self::DragAndDropTextEditing,
        Self::HighlightCurrentLine,
        Self::ShowStructureGuideLines,
        Self::ShowEditingContext,
        Self::ShowCaretPosition,
        Self::ShowIndentation,
        Self::ShowLineEndings,
        Self::StickyScroll,
        Self::ShowSelectionCount,
        Self::ShowTypingMode,
        Self::AutomaticDelimiterHighlighting,
        Self::BracePairColorization,
        Self::ViewWhiteSpace,
        Self::ViewBidirectionalControlCharacters,
        Self::ViewZeroWidthCharacters,
        Self::ShowErrorSquiggles,
        Self::AdaptiveFormatting,
        Self::BoxSelection,
        Self::ShowFileHealthIndicator,
        Self::ShowErrorsInScrollBar,
        Self::FollowProjectCodingConventions,
    ];

    /// Returns its setting.
    const fn setting(self) -> &'static Setting<bool> {
        match self {
            Self::SelectSubwordOnDoubleClick => &SELECT_SUBWORD_ON_DOUBLE_CLICK,
            Self::CutOrCopyLineWithoutSelection => &CUT_OR_COPY_LINE_WITHOUT_SELECTION,
            Self::TrackChanges => &TRACK_CHANGES,
            Self::SurroundSelections => &SURROUND_SELECTIONS,
            Self::SelectionMargin => &SELECTION_MARGIN,
            Self::IndicatorMargin => &INDICATOR_MARGIN,
            Self::DragAndDropTextEditing => &DRAG_AND_DROP_TEXT_EDITING,
            Self::HighlightCurrentLine => &HIGHLIGHT_CURRENT_LINE,
            Self::ShowStructureGuideLines => &SHOW_STRUCTURE_GUIDE_LINES,
            Self::ShowEditingContext => &SHOW_EDITING_CONTEXT,
            Self::ShowCaretPosition => &SHOW_CARET_POSITION,
            Self::ShowIndentation => &SHOW_INDENTATION,
            Self::ShowLineEndings => &SHOW_LINE_ENDINGS,
            Self::StickyScroll => &STICKY_SCROLL,
            Self::ShowSelectionCount => &SHOW_SELECTION_COUNT,
            Self::ShowTypingMode => &SHOW_TYPING_MODE,
            Self::AutomaticDelimiterHighlighting => &AUTOMATIC_DELIMITER_HIGHLIGHTING,
            Self::BracePairColorization => &BRACE_PAIR_COLORIZATION,
            Self::ViewWhiteSpace => &VIEW_WHITE_SPACE,
            Self::ViewBidirectionalControlCharacters => &VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS,
            Self::ViewZeroWidthCharacters => &VIEW_ZERO_WIDTH_CHARACTERS,
            Self::ShowErrorSquiggles => &SHOW_ERROR_SQUIGGLES,
            Self::AdaptiveFormatting => &ADAPTIVE_FORMATTING,
            Self::BoxSelection => &BOX_SELECTION,
            Self::ShowFileHealthIndicator => &SHOW_FILE_HEALTH_INDICATOR,
            Self::ShowErrorsInScrollBar => &SHOW_ERRORS_IN_SCROLL_BAR,
            Self::FollowProjectCodingConventions => &FOLLOW_PROJECT_CODING_CONVENTIONS,
        }
    }

    /// Returns the bit that stands for it in [`FollowedSettings`].
    const fn bit(self) -> u64 {
        1 << self as u64
    }
}

/// The settings that an editor follows, as they were when they last changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FollowedSettings {
    /// The switches that are on, each by its bit.
    switches_on: u64,
    /// How many lines stay at the top, and which.
    pub(crate) sticky_lines: StickySettings,
    /// How much higher the rows are than the text needs (LINESPACE-001).
    pub(crate) line_spacing: LineSpacing,
    /// How far the wheel and a touchpad scroll (EDITOR-040).
    pub(crate) scrolling: ScrollingSensitivities,
}

impl FollowedSettings {
    /// Returns the settings as the settings registry holds them.
    pub(crate) fn read(app: &App) -> Self {
        let on = EditorSwitch::ALL.iter().filter(|switch| SettingsRegistry::get(app, switch.setting()));
        Self {
            switches_on: on.fold(0, |bits, switch| bits | switch.bit()),
            sticky_lines: StickySettings::read(app),
            line_spacing: SettingsRegistry::get(app, &LINE_SPACING),
            scrolling: ScrollingSensitivities::read(app),
        }
    }

    /// Returns whether `switch` is on.
    pub(crate) const fn is_on(self, switch: EditorSwitch) -> bool {
        self.switches_on & switch.bit() != 0
    }

    /// Returns whether the bottom bar has the item of `switch`, one of those that belong to the editing context (EDITOR-041).
    pub(crate) const fn shows_in_bottom_bar(self, switch: EditorSwitch) -> bool {
        self.is_on(EditorSwitch::ShowEditingContext) && self.is_on(switch)
    }
}

/// Registers the settings that every open editor follows.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_followed_settings(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name: &'static str| CommandError::DuplicateId { id: CommandId::new(name) };
    for switch in EditorSwitch::ALL {
        SettingsRegistry::register(app, switch.setting()).map_err(duplicate)?;
    }
    SettingsRegistry::register(app, &LINE_SPACING).map_err(duplicate)?;
    register_scrolling_sensitivities(app)?;
    register_sticky_settings(app)
}

impl EditorView {
    /// Follows the settings while the returned subscription is kept: a change shows in this editor at once.
    pub(crate) fn follow_editor_settings(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(|this, settings_context| {
            let settings = FollowedSettings::read(settings_context);
            let before = mem::replace(&mut this.followed_settings, settings);
            if before != settings {
                this.apply_followed_settings(settings_context);
                if before.is_on(EditorSwitch::FollowProjectCodingConventions) != settings.is_on(EditorSwitch::FollowProjectCodingConventions) {
                    this.follow_conventions_option(settings_context);
                }
                this.measure_lines(settings_context);
                if before.is_on(EditorSwitch::TrackChanges) != settings.is_on(EditorSwitch::TrackChanges) {
                    this.follow_change_tracking(settings_context);
                }
                if before.is_on(EditorSwitch::FollowProjectCodingConventions) != settings.is_on(EditorSwitch::FollowProjectCodingConventions) {
                    this.follow_conventions_option(settings_context);
                }
                settings_context.notify();
            }
        })
    }

    /// Returns where everything is in an editor of `model`, whose characters are `character_width` wide, with the margins that the settings ask for
    /// (EDITOR-003, EDITOR-009).
    pub(crate) fn geometry_of(&self, model: &EditorModel, metrics: &ThemeMetrics, character_width: f32) -> EditorGeometry {
        // The text of a feature has no breakpoints, and its boxes are elsewhere (MERGEEDITOR-030).
        let has_indicator_margin = self.look_in_tab.is_none() && self.followed_settings.is_on(EditorSwitch::IndicatorMargin);
        // Icons that share the indicator margin get a strip of their own when that is gone (INHERIT-008).
        let inheritance = match self.inheritance.place() {
            InheritanceMarginPlace::Combined if !has_indicator_margin => InheritanceMarginPlace::Separate,
            place @ (InheritanceMarginPlace::Hidden | InheritanceMarginPlace::Separate | InheritanceMarginPlace::Combined) => place,
        };
        let whole = EditorGeometry::new(metrics, model.settings(), model.zoom(), character_width, model.snapshot().line_count(), inheritance);
        let geometry = if has_indicator_margin { whole } else { whole.without_indicator_margin() };
        let geometry = if self.followed_settings.is_on(EditorSwitch::SelectionMargin) { geometry } else { geometry.without_selection_margin() };
        if self.look_in_tab.as_ref().is_some_and(|look| look.box_strip == BoxStrip::BesideNumbers) {
            return geometry.with_box_strip(metrics.merge_box_strip_width.get());
        }
        if self.margin_notes.is_some() { geometry.with_notes_margin(metrics.editor_notes_margin.get()) } else { geometry }
    }

    /// Gives the open text what it needs to know of the settings.
    pub(crate) fn apply_followed_settings(&mut self, app: &App) {
        let settings = self.followed_settings;
        self.take_over_line_spacing(app);
        self.apply_conventions();
        let Ok(model) = self.model_mut() else { return };
        if settings.is_on(EditorSwitch::ShowStructureGuideLines) {
            model.show_structure_guides();
        } else {
            model.hide_structure_guides();
        }

        model.set_rectangle_editing(if settings.is_on(EditorSwitch::BoxSelection) { RectangleEditing::Box } else { RectangleEditing::Carets });
        let surrounds = settings.is_on(EditorSwitch::SurroundSelections);
        model.set_typing_over_selection(if surrounds { TypingOverSelection::Surrounds } else { TypingOverSelection::Replaces });
        let layout = model.settings().column_layout();
        model.show_invisible_characters(shown_by(settings));
        if model.settings().column_layout() != layout {
            // What measures the lines by the old columns is of no use any more.
            self.measuring_task = None;
        }
    }
}
