//! Where the editor's horizontal scroll bar is (EDITOR-039).

use std::mem;

use gpui::{Context, Pixels, Subscription};
use rustide_theme::ThemeMetrics;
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
    /// What the last frame was made with.
    drawn: DrawnScrollBar,
    /// Follows the setting.
    _subscription: Subscription,
}

/// What a frame was made with.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DrawnScrollBar {
    /// Whether the scroll bar is shown in it.
    is_shown: bool,
    /// How high the row above the bottom bar is that the scroll bar has when it is shown, or `None` when its place is in the bottom bar.
    row_height: Option<f32>,
}

/// The thumb of the horizontal scroll bar while it is dragged (EDITOR-137).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldThumb {
    /// How far right of its left edge the pointer holds it.
    pub(crate) grab: f32,
    /// How many columns the whole bar stood for when the drag began. It stands for as many until the release, so that the thumb keeps its width.
    pub(crate) columns: f32,
    /// Where its track begins, from the left edge of the window.
    pub(crate) track_left: Pixels,
    /// How wide the track is.
    pub(crate) track: f32,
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
        let location = SettingsRegistry::get(context, &HORIZONTAL_SCROLL_BAR_LOCATION);
        Self { location, drawn: DrawnScrollBar::default(), _subscription: subscription }
    }

    /// Takes note of what a frame is made with: whether the scroll bar `is_shown`, and that the bottom bar has `room` left for it.
    pub(crate) fn draw(&mut self, is_shown: bool, room: f32, metrics: &ThemeMetrics) {
        let is_above_bottom_bar = self.is_above_bottom_bar(room, metrics.editor_horizontal_scroll_bar_room.get());
        self.drawn = DrawnScrollBar { is_shown, row_height: is_above_bottom_bar.then(|| metrics.editor_bottom_bar_height.get()) };
    }

    /// Exchanges what the last frame was made with for `other`: what the last frame of another pane of the editor was made with (SPLIT-006). The setting
    /// is one for both.
    pub(crate) const fn exchange_drawn(&mut self, other: &mut DrawnScrollBar) {
        mem::swap(&mut self.drawn, other);
    }

    /// Returns whether the scroll bar is shown in the frame.
    pub(crate) const fn is_shown(&self) -> bool {
        self.drawn.is_shown
    }

    /// Returns how high the row above the bottom bar is that the scroll bar has when it is shown, or `None` when its place is in the bottom bar.
    pub(crate) const fn row_height(&self) -> Option<f32> {
        self.drawn.row_height
    }

    /// Returns how much higher the text area gets when the scroll bar is shown or not, as `will_be_shown` says: less than nothing when it gets a row.
    pub(crate) fn room_gained(&self, will_be_shown: bool) -> f32 {
        match (self.drawn.is_shown, will_be_shown) {
            (true, false) => self.drawn.row_height.unwrap_or_default(),
            (false, true) => -self.drawn.row_height.unwrap_or_default(),
            (true, true) | (false, false) => 0.0,
        }
    }

    /// Returns whether the scroll bar has a row of its own above the bottom bar, which has `room` left for it where `needed` is enough.
    fn is_above_bottom_bar(&self, room: f32, needed: f32) -> bool {
        match self.location {
            HorizontalScrollBarLocation::Adjust => room < needed,
            HorizontalScrollBarLocation::InBottomBar => false,
            HorizontalScrollBarLocation::AboveBottomBar => true,
        }
    }
}
