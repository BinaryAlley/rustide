//! Showing characters that cannot be seen (specs/editor/invisible-characters.md): the settings, the command that shows white space, and the state.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId};
use rustide_editor::{EditorModel, InvisibleCharacters};
use rustide_user_interface::{CommandDispatcher, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_commands::{KEY_CONTEXT, target_editor},
    followed_settings::{EditorSwitch, FollowedSettings},
};

/// Whether spaces and tabs have marks (INVISCHAR-004).
pub(crate) const VIEW_WHITE_SPACE: Setting<bool> =
    Setting { name: "editor.view-white-space", default: false, description: "Whether spaces are drawn as small dots and tabs as arrows." };

/// Edit > Advanced > View White Space (MENUBAR-031).
const TOGGLE_WHITE_SPACE: CommandId = CommandId::new("edit.view-white-space");

/// Returns which characters an editor shows that follows `settings`.
pub(crate) const fn shown_by(settings: FollowedSettings) -> InvisibleCharacters {
    InvisibleCharacters { should_show_white_space: settings.is_on(EditorSwitch::ViewWhiteSpace) }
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

impl EditorView {
    /// Returns `state` with what it says about the characters that cannot be seen added (INVISCHAR-041).
    pub(crate) fn with_invisible_characters(&self, mut state: Value) -> Value {
        if let (Some(fields), Some(model)) = (state.as_object_mut(), self.model()) {
            fields.insert("invisibleCharacters".to_owned(), state_of(model));
        }
        state
    }
}

/// Returns what automation shows about the characters of `model` that cannot be seen.
fn state_of(model: &EditorModel) -> Value {
    json!({ "viewsWhiteSpace": model.settings().invisible_characters.should_show_white_space })
}
