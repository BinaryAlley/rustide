//! The [`BoxPlace`] type.

use gpui::{App, point, px, size};
use rustide_user_interface::{ActiveTheme, DialogPlace, Setting, SettingsRegistry, to_pixels};

/// Where the user left the box.
const PLACE: Setting<Option<BoxPlace>> = Setting {
    name: "go-to-all.place",
    default: None,
    description: "The size of the box of Go To All, and how far its middle is from the middle of the main window, in logical pixels.",
};

/// How far the box may be from where it was before that counts as moved. What the system draws around a window shifts its middle by a few pixels.
const TOLERANCE: f32 = 9.0;

/// The size of the box and its place, as the settings keep them (GOTOALL-002).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BoxPlace {
    /// The width.
    width: f32,
    /// The height.
    height: f32,
    /// How far to the right of the middle of the main window its middle is.
    from_middle_right: f32,
    /// How far below.
    from_middle_down: f32,
}

impl BoxPlace {
    /// Registers the setting.
    ///
    /// # Errors
    ///
    /// Returns its name when it is registered already.
    pub(crate) fn register_setting(app: &mut App) -> Result<(), &'static str> {
        SettingsRegistry::register(app, &PLACE)
    }

    /// Returns where the box opens: where the user left it, or in the middle of the main window. It is never smaller than it can be made, whatever the settings
    /// file says.
    pub(crate) fn to_open_at(app: &App) -> DialogPlace {
        let metrics = ActiveTheme::of(app).metrics;
        let usual = size(to_pixels(metrics.go_to_all_width), to_pixels(metrics.go_to_all_height));
        let smallest = size(to_pixels(metrics.go_to_all_smallest_width), to_pixels(metrics.go_to_all_smallest_height));
        SettingsRegistry::get(app, &PLACE).map_or_else(
            || DialogPlace::in_middle(usual),
            |kept| DialogPlace {
                size: size(px(kept.width), px(kept.height)).max(&smallest),
                offset: point(px(kept.from_middle_right), px(kept.from_middle_down)),
            },
        )
    }

    /// Keeps `place`, unless the box has hardly moved.
    pub(crate) fn keep(place: DialogPlace, app: &mut App) {
        let before = Self::to_open_at(app);
        let differences =
            [place.size.width - before.size.width, place.size.height - before.size.height, place.offset.x - before.offset.x, place.offset.y - before.offset.y];
        if differences.into_iter().all(|difference| f32::from(difference).abs() <= TOLERANCE) {
            return;
        }
        let kept = Self {
            width: place.size.width.into(),
            height: place.size.height.into(),
            from_middle_right: place.offset.x.into(),
            from_middle_down: place.offset.y.into(),
        };
        SettingsRegistry::set(app, &PLACE, Some(kept));
    }
}
