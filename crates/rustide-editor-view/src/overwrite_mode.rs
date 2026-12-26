//! The overwrite mode of the text editor (specs/editor/overwrite-mode.md): its command, its wide caret, what input methods do in it, and its item in the bottom
//! bar.

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::{EditorModel, Selection, Selections, TypingMode, visual_column};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, Setting, TooltipView, text_width, to_color, to_pixels};

use crate::{
    EditorView,
    editor_commands::{EditAction, EditorAction},
    followed_settings::EditorSwitch,
};

/// Switches between inserting and overwriting (OVERWRITE-001).
const TOGGLE_OVERWRITE_MODE: CommandId = CommandId::new("edit.toggle-overwrite-mode");

/// Whether the bottom bar says that typing overwrites (OVERWRITE-031).
pub(crate) const SHOW_TYPING_MODE: Setting<bool> = Setting {
    name: "editor.show-typing-mode",
    default: true,
    description: "Whether the bottom bar of the text editor shows that typing overwrites (OVR), while it does.",
};

/// What the item says (OVERWRITE-030).
const OVERWRITING: &str = "OVR";

impl EditorView {
    /// Types `text` over what is selected, for an input method. While it `is_composing`, nothing behind the text is replaced (OVERWRITE-015).
    ///
    /// # Errors
    ///
    /// Returns why the text could not be typed.
    pub(crate) fn type_from_platform(&mut self, text: &str, is_composing: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.with_mode_of_platform(is_composing, |view| {
            view.run_action(EditorAction::Edit(EditAction::InsertText), &CommandArguments::default().with("text", text), context)
        })
    }

    /// Puts `text` of an input method in the place of `composed`, what it composed at each of several carets. While it `is_composing`, nothing behind that is
    /// replaced (OVERWRITE-011, OVERWRITE-015).
    ///
    /// # Errors
    ///
    /// Returns why the text could not be typed.
    pub(crate) fn replace_composed(&mut self, composed: &Selections, text: &str, is_composing: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        self.with_mode_of_platform(is_composing, |view| view.change_and_follow(context, |model| model.replace_composed(composed, text)))
    }

    /// Lets `work` type what an input method gives, which inserts while the method `is_composing`.
    fn with_mode_of_platform(&mut self, is_composing: bool, work: impl FnOnce(&mut Self) -> Result<(), String>) -> Result<(), String> {
        let mode = self.model().map(EditorModel::typing_mode).filter(|_| is_composing);
        self.set_typing_mode(mode.map(|_| TypingMode::Inserting));
        let typed = work(self);
        self.set_typing_mode(mode);
        typed
    }

    /// Returns what the finished `text` of an input method replaces, which composed the text in `composed`: that, and while overwriting as many characters
    /// behind it as the finished text has (OVERWRITE-015).
    pub(crate) fn replaced_by_finished_text(&self, composed: Range<ByteOffset>, text: &str) -> Range<ByteOffset> {
        match self.model() {
            Some(model) if model.typing_mode() == TypingMode::Overwriting => composed.start..model.end_overwritten_by(composed.end, text),
            Some(_) | None => composed,
        }
    }

    /// Sets what typing does, if `mode` says it and the text is open.
    fn set_typing_mode(&mut self, mode: Option<TypingMode>) {
        if let (Some(mode), Ok(model)) = (mode, self.model_mut()) {
            model.set_typing_mode(mode);
        }
    }

    /// Returns whether the bottom bar has something to say about the typing mode: only while the document overwrites (OVERWRITE-030).
    fn tells_typing_mode(&self) -> bool {
        let is_overwriting = self.model().is_some_and(|model| model.typing_mode() == TypingMode::Overwriting);
        is_overwriting && !self.embedding.is_peeked() && self.followed_settings.shows_in_bottom_bar(EditorSwitch::ShowTypingMode)
    }

    /// Returns how much room the item takes in the bottom bar, with the gap beside it: none while there is no item.
    pub(crate) fn typing_mode_room(&self, theme: &Theme, window: &Window) -> f32 {
        if !self.tells_typing_mode() {
            return 0.0;
        }
        let metrics = &theme.metrics;
        f32::from(text_width(window, theme, OVERWRITING)) + 2.0 * (metrics.editor_bottom_bar_item_padding.get() + 1.0) + metrics.editor_bottom_bar_gap.get()
    }

    /// Returns the item, a box that says that typing overwrites and switches back when it is clicked, or `None` when there is nothing to say or the bar is too
    /// narrow for it (OVERWRITE-030).
    pub(crate) fn render_typing_mode(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        if !self.tells_typing_mode() || self.bottom_bar_room < self.typing_mode_room(theme, window) {
            return None;
        }
        let arguments = CommandArguments::default().with("path", self.file_path().to_string_lossy());
        let item = div()
            .id("editor-typing-mode")
            .debug_selector(|| "editor-typing-mode".to_owned())
            .flex_none()
            .px(to_pixels(theme.metrics.editor_bottom_bar_item_padding))
            .border_1()
            .border_color(to_color(theme.colors.zoom_box_border))
            .text_color(to_color(theme.colors.editor_bottom_bar_text))
            .tooltip(TooltipView::builder("Typing overwrites. Click to insert instead."))
            // The keyboard stays in the text.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_click(move |_, _, app| toggle(&arguments, app))
            .child(OVERWRITING);
        Some(item.into_any_element())
    }
}

/// Runs the command that switches, as a click on the item does.
fn toggle(arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(TOGGLE_OVERWRITE_MODE, arguments, app);
    tracing::debug!(?outcome, "the item of the typing mode was clicked");
}

/// Returns how many columns the caret of `selection` in `model` covers, at which typing would replace a character, or `None` where the caret is a thin one
/// (OVERWRITE-020).
pub(crate) fn columns_of_wide_caret(model: &EditorModel, selection: Selection) -> Option<usize> {
    let overwritten = model.overwritten_by_typing(selection)?;
    let snapshot = model.snapshot();
    let column = |offset: ByteOffset| visual_column(&snapshot, offset, model.settings().column_layout());
    Some(column(overwritten.end).saturating_sub(column(overwritten.start)).max(1))
}

#[cfg(test)]
#[path = "../tests/unit/overwrite_mode.rs"]
mod tests;
