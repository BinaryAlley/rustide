//! Showing characters that cannot be seen (specs/editor/invisible-characters.md): the settings, the command that shows white space, and the state.

use std::rc::Rc;

use gpui::{App, Pixels, Point, Window};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_editor::{EditorModel, InvisibleCharacters};
use rustide_theme::{Theme, ThemeColors};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::EditorGeometry,
    followed_settings::{EditorSwitch, FollowedSettings},
    placeholder_marks::{FramePlaceholders, paint_placeholder_boxes, placeholders_in},
    text_pieces::TextOrder,
    white_space_marks::{WhiteSpaceMark, WhiteSpaceMetrics, paint_white_space, white_space_in},
};

/// Whether spaces and tabs have marks (INVISCHAR-004).
pub(crate) const VIEW_WHITE_SPACE: Setting<bool> =
    Setting { name: "editor.view-white-space", default: false, description: "Whether spaces are drawn as small dots and tabs as arrows." };

/// Whether the characters that turn the direction of text have placeholders (INVISCHAR-013).
pub(crate) const VIEW_BIDIRECTIONAL_CONTROL_CHARACTERS: Setting<bool> = Setting {
    name: "editor.view-bidirectional-control-characters",
    default: true,
    description: "Whether characters that turn the direction of text are drawn as their codes, and all code in the order that it has in the file.",
};

/// Whether the characters without a width have placeholders (INVISCHAR-021).
pub(crate) const VIEW_ZERO_WIDTH_CHARACTERS: Setting<bool> = Setting {
    name: "editor.view-zero-width-characters",
    default: false,
    description: "Whether characters that take no room of their own are drawn as their codes.",
};

/// Edit > Advanced > View White Space (MENUBAR-031).
const TOGGLE_WHITE_SPACE: CommandId = CommandId::new("edit.view-white-space");

/// Returns which characters an editor shows that follows `settings`.
pub(crate) const fn shown_by(settings: FollowedSettings) -> InvisibleCharacters {
    InvisibleCharacters {
        should_show_white_space: settings.is_on(EditorSwitch::ViewWhiteSpace),
        should_show_bidirectional_controls: settings.is_on(EditorSwitch::ViewBidirectionalControlCharacters),
        should_show_zero_width: settings.is_on(EditorSwitch::ViewZeroWidthCharacters),
    }
}

/// Registers the command. It and the setting [`VIEW_WHITE_SPACE`] are the same thing: it changes the setting, which every editor follows.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_white_space_command(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::set_enablement(app, TOGGLE_WHITE_SPACE, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
    let toggle = Command::new(TOGGLE_WHITE_SPACE, "View White Space").with_shortcut("Ctrl+E, S").with_shortcut_context(KEY_CONTEXT);
    CommandDispatcher::register(
        app,
        toggle,
        Some(Rc::new(|_, run_app| {
            let is_on = SettingsRegistry::get(run_app, &VIEW_WHITE_SPACE);
            SettingsRegistry::set(run_app, &VIEW_WHITE_SPACE, !is_on);
            Ok(())
        })),
    )
}

/// What a frame shows of the characters that cannot be seen.
pub(crate) struct InvisibleCharacterMarks {
    /// The placeholders (INVISCHAR-011).
    pub(crate) placeholders: FramePlaceholders,
    /// The order in which the text of a row is drawn (INVISCHAR-012).
    pub(crate) text_order: TextOrder,
    /// The marks of the spaces and tabs (INVISCHAR-001).
    white_space: Vec<WhiteSpaceMark>,
    /// The sizes of these marks at the zoom.
    white_space_metrics: WhiteSpaceMetrics,
}

impl InvisibleCharacterMarks {
    /// Returns what `frame`, which shows `model` by `geometry` in `viewport`, has of them.
    pub(crate) fn in_frame(model: &EditorModel, frame: &EditorFrame, (geometry, viewport): (&EditorGeometry, Viewport), theme: &Theme) -> Self {
        Self {
            placeholders: placeholders_in(model, frame, (geometry, viewport), &theme.colors),
            text_order: TextOrder::of(model.settings().invisible_characters),
            white_space: white_space_in(model, frame, (geometry, viewport)),
            white_space_metrics: WhiteSpaceMetrics::new(&theme.metrics, geometry.scale),
        }
    }

    /// Paints the marks, placed by `at`, over the text.
    pub(crate) fn paint(&self, colors: &ThemeColors, at: &impl Fn(f32, f32) -> Point<Pixels>, window: &mut Window) {
        paint_placeholder_boxes(&self.placeholders.boxes, colors, at, window);
        paint_white_space(&self.white_space, self.white_space_metrics, colors, at, window);
    }
}

impl EditorView {
    /// Returns `state` with what it says about the characters that cannot be seen added (INVISCHAR-041).
    pub(crate) fn with_invisible_characters(&self, mut state: Value) -> Value {
        if let (Some(fields), Some(model)) = (state.as_object_mut(), self.model()) {
            fields.insert("invisibleCharacters".to_owned(), self.invisible_characters_state(model));
        }
        state
    }

    /// Returns what automation shows about the characters of `model` that cannot be seen.
    fn invisible_characters_state(&self, model: &EditorModel) -> Value {
        let shown = model.settings().invisible_characters;
        json!({
            "viewsWhiteSpace": shown.should_show_white_space,
            "viewsBidirectionalControlCharacters": shown.should_show_bidirectional_controls,
            "viewsZeroWidthCharacters": shown.should_show_zero_width,
            "placeholders": self.placeholders_state(model),
        })
    }
}
