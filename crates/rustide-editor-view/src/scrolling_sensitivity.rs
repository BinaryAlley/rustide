//! How far the wheel and a touchpad scroll an editor (EDITOR-040): the [`ScrollingSensitivities`] type.

use gpui::{App, ScrollDelta, ScrollEvent};
use rustide_commands::{CommandError, CommandId};
use rustide_user_interface::{Setting, SettingsRegistry};

/// How many lines one step of the wheel scrolls.
pub(crate) const VERTICAL_SCROLLING_SENSITIVITY: Setting<ScrollingSensitivity> = Setting {
    name: "editor.vertical-scrolling-sensitivity",
    default: ScrollingSensitivity(3),
    description: "How many lines one step of the mouse wheel scrolls the text editor, from 1 to 100. A touchpad scrolls farther in proportion.",
};

/// How many characters one step of the wheel scrolls to the side.
pub(crate) const HORIZONTAL_SCROLLING_SENSITIVITY: Setting<ScrollingSensitivity> = Setting {
    name: "editor.horizontal-scrolling-sensitivity",
    default: ScrollingSensitivity(10),
    description: "How many characters one step of the mouse wheel scrolls the text editor to the side, from 1 to 100. A touchpad scrolls farther in proportion.",
};

/// What operating systems report for one step of the wheel, as long as the user has not made the wheel faster or slower there.
const REPORTED_FOR_ONE_STEP: f32 = 3.0;

/// How many lines or characters one step of the wheel scrolls: 1 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub(crate) struct ScrollingSensitivity(u8);

impl ScrollingSensitivity {
    /// Returns how many lines or characters `reported`, a distance that the operating system reports in steps of the wheel, scrolls.
    fn of_wheel(self, reported: f32) -> f32 {
        reported / REPORTED_FOR_ONE_STEP * f32::from(self.0)
    }

    /// Returns how many times as far as with `default` something scrolls.
    fn relative_to(self, default: Self) -> f32 {
        f32::from(self.0) / f32::from(default.0)
    }
}

impl From<ScrollingSensitivity> for u8 {
    fn from(sensitivity: ScrollingSensitivity) -> Self {
        sensitivity.0
    }
}

impl TryFrom<u8> for ScrollingSensitivity {
    type Error = String;

    fn try_from(count: u8) -> Result<Self, Self::Error> {
        if (1..=100).contains(&count) { Ok(Self(count)) } else { Err(format!("{count} is not from 1 to 100")) }
    }
}

/// How far the wheel and a touchpad scroll, down and to the side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScrollingSensitivities {
    /// How many lines one step scrolls.
    vertical: ScrollingSensitivity,
    /// How many characters one step scrolls to the side.
    horizontal: ScrollingSensitivity,
}

impl ScrollingSensitivities {
    /// Returns what the settings of `app` say now.
    pub(crate) fn read(app: &App) -> Self {
        Self {
            vertical: SettingsRegistry::get(app, &VERTICAL_SCROLLING_SENSITIVITY),
            horizontal: SettingsRegistry::get(app, &HORIZONTAL_SCROLLING_SENSITIVITY),
        }
    }

    /// Returns how many rows down and how many columns to the right `event` scrolls a text whose rows are `row_height` high and whose characters are
    /// `character_width` wide. With Shift everything goes to the side; some systems report it that way already.
    pub(crate) fn distance(self, event: &ScrollEvent, row_height: f32, character_width: f32) -> (f32, f32) {
        let sideways = |across: f32, down: f32| if event.modifiers.shift { (across + down, 0.0) } else { (across, down) };
        match event.delta {
            ScrollDelta::Lines(lines) => {
                let (across, down) = sideways(lines.x, lines.y);
                (-self.vertical.of_wheel(down), -self.horizontal.of_wheel(across))
            }
            ScrollDelta::Pixels(pixels) => {
                let (across, down) = sideways(f32::from(pixels.x), f32::from(pixels.y));
                (
                    -down / row_height * self.vertical.relative_to(VERTICAL_SCROLLING_SENSITIVITY.default),
                    -across / character_width * self.horizontal.relative_to(HORIZONTAL_SCROLLING_SENSITIVITY.default),
                )
            }
        }
    }
}

/// Registers both settings.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_scrolling_sensitivities(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &VERTICAL_SCROLLING_SENSITIVITY)
        .and_then(|()| SettingsRegistry::register(app, &HORIZONTAL_SCROLLING_SENSITIVITY))
        .map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}
