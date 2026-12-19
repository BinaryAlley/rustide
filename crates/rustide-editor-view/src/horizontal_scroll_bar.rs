//! Where the editor's horizontal scroll bar is (EDITOR-039).

use gpui::{Context, Subscription};
use rustide_user_interface::{Setting, SettingsRegistry};

use crate::EditorView;

/// Where the horizontal scroll bar of editors is.
pub(crate) const HORIZONTAL_SCROLL_BAR_LOCATION: Setting<HorizontalScrollBarLocation> = Setting {
    name: "editor.horizontal-scroll-bar-location",
    default: HorizontalScrollBarLocation::Adjust,
    description: "Where the horizontal scroll bar of the text editor is: in-bottom-bar, above-bottom-bar, or adjust for in the bottom bar while there is room.",
};

/// Where the horizontal scroll bar can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum HorizontalScrollBarLocation {
    /// In the bottom bar while there is room, otherwise above it.
    #[default]
    Adjust,
    /// In the bottom bar, however narrow.
    InBottomBar,
    /// In a row of its own between the text and the bottom bar.
    AboveBottomBar,
}

/// Where the horizontal scroll bar of one editor is, as the setting says now.
#[derive(Debug)]
pub(crate) struct HorizontalScrollBarPlace {
    /// What the setting says.
    location: HorizontalScrollBarLocation,
    /// Follows the setting.
    _subscription: Subscription,
}

impl HorizontalScrollBarPlace {
    /// Returns the place in the editor that `context` updates, which is drawn again when the setting changes it.
    pub(crate) fn new(context: &mut Context<'_, EditorView>) -> Self {
        let subscription = context.observe_global::<SettingsRegistry>(|editor, context| {
            let location = SettingsRegistry::get(context, &HORIZONTAL_SCROLL_BAR_LOCATION);
            if location != editor.horizontal_scroll_bar.location {
                editor.horizontal_scroll_bar.location = location;
                context.notify();
            }
        });
        Self { location: SettingsRegistry::get(context, &HORIZONTAL_SCROLL_BAR_LOCATION), _subscription: subscription }
    }

    /// Returns whether the scroll bar has a row of its own above the bottom bar, which has `room` left for it where `needed` is enough.
    pub(crate) fn is_above_bottom_bar(&self, room: f32, needed: f32) -> bool {
        match self.location {
            HorizontalScrollBarLocation::Adjust => room < needed,
            HorizontalScrollBarLocation::InBottomBar => false,
            HorizontalScrollBarLocation::AboveBottomBar => true,
        }
    }
}
