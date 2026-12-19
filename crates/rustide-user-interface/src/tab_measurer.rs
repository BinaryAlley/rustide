//! The [`TabMeasurer`] type: how wide each document tab is and what its label says, kept from one frame to the next (DOCWELL-008, DOCWELL-024).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{App, FontWeight, SharedString, Window};
use rustide_theme::Theme;

use crate::{
    SettingsRegistry,
    document_well_settings::{MAXIMUM_TAB_WIDTH, MINIMUM_TAB_WIDTH},
    middle_ellipsis::shorten_in_middle,
    text_measure::text_width_in_weight,
};

/// The measures of the document tabs. A tab is measured again only when its label, or whether it is the active one, changes, or the theme or the settings do:
/// measuring hundreds of labels would take much of a frame.
#[derive(Debug, Default)]
pub(crate) struct TabMeasurer {
    /// What every measure depends on.
    basis: Option<MeasureBasis>,
    /// The measure of each tab, by its document's path.
    measures: HashMap<PathBuf, TabMeasure>,
}

/// How one document tab is laid out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabMeasure {
    /// The whole label: the document's name, with "*" when there are unsaved changes.
    full_label: SharedString,
    /// Whether the label is in the active tab's weight.
    is_active: bool,
    /// The label drawn, shortened in the middle when the whole one needs too much room. It is empty when there is no room for any of it.
    pub(crate) label: SharedString,
    /// The tab's width, in logical pixels.
    pub(crate) width: f32,
    /// Whether there is room for the pin button, which gives way before the close button does.
    pub(crate) has_pin_button: bool,
}

/// The room in a document tab, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TabRoom {
    /// How narrow a tab may be.
    minimum: f32,
    /// How wide a tab may be.
    maximum: f32,
    /// What a tab needs for everything but its label: the insets, the two buttons and the gaps between them.
    around_label: f32,
}

/// What the measure of every tab depends on. When any of it changes, all tabs are measured again.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MeasureBasis {
    /// The font of the labels.
    family: &'static str,
    /// The size of the labels.
    size: f32,
    /// The weight of the active tab's label.
    active_weight: f32,
    /// The room in a tab.
    room: TabRoom,
}

impl TabMeasurer {
    /// Prepares for measuring the tabs of a frame: what was measured with another theme or other settings is forgotten.
    pub(crate) fn begin_frame(&mut self, theme: &Theme, app: &App) {
        let basis = MeasureBasis::new(theme, app);
        if self.basis != Some(basis) {
            self.basis = Some(basis);
            self.measures.clear();
        }
    }

    /// Returns the measure of the tab of the document at `path`, whose whole label is `full_label`.
    pub(crate) fn measure(&mut self, path: &Path, full_label: SharedString, is_active: bool, theme: &Theme, window: &Window) -> TabMeasure {
        let known = self.measures.get(path).filter(|measure| measure.full_label == full_label && measure.is_active == is_active);
        if let Some(known) = known {
            return known.clone();
        }
        let room = self.basis.map_or(TabRoom { minimum: 0.0, maximum: 0.0, around_label: 0.0 }, |basis| basis.room);
        let weight = if is_active { FontWeight(theme.fonts.active_document_tab_weight) } else { FontWeight::NORMAL };
        let measure = room.fit(full_label, is_active, |text| f32::from(text_width_in_weight(window, theme, text, weight)));
        self.measures.insert(path.to_path_buf(), measure.clone());
        measure
    }

    /// Ends the frame, whose tabs are those for which `is_open` returns `true`: the measures of the other `tab_count` tabs are forgotten.
    pub(crate) fn end_frame(&mut self, tab_count: usize, is_open: impl Fn(&Path) -> bool) {
        if self.measures.len() > tab_count {
            self.measures.retain(|path, _| is_open(path));
        }
    }
}

impl TabRoom {
    /// Returns the measure of a tab whose whole label is `full_label`, in which `measure` finds texts as wide as they are: as wide as it needs to be within the
    /// limits. On a tab too narrow for everything the label gives way first, down to nothing, then the pin button.
    fn fit(self, full_label: SharedString, is_active: bool, measure: impl Fn(&str) -> f32) -> TabMeasure {
        let room_for_label = self.maximum - self.around_label;
        let shortened = shorten_in_middle(&full_label, room_for_label, &measure);
        let shortened_width = measure(&shortened);
        let (label, label_width) = if shortened_width <= room_for_label { (shortened, shortened_width) } else { (String::new(), 0.0) };
        let width = (self.around_label + label_width).ceil().max(self.minimum).min(self.maximum);
        TabMeasure { full_label, is_active, label: label.into(), width, has_pin_button: self.around_label <= self.maximum }
    }
}

impl MeasureBasis {
    /// Returns what measures depend on with `theme` and the user's settings as they are now. The limits of the settings include the gap after a tab, which is
    /// not part of the tab, and the maximum counts for both when the minimum is above it (DOCWELL-008).
    fn new(theme: &Theme, app: &App) -> Self {
        let metrics = &theme.metrics;
        let gap = metrics.document_tab_gap.get();
        let maximum = SettingsRegistry::get(app, &MAXIMUM_TAB_WIDTH);
        let minimum = SettingsRegistry::get(app, &MINIMUM_TAB_WIDTH).min(maximum);
        let around_label = metrics.document_tab_label_inset.get()
            + 3.0 * metrics.document_tab_button_gap.get()
            + 2.0 * metrics.icon_size.get()
            + metrics.document_tab_end_padding.get();
        Self {
            family: theme.fonts.user_interface_family,
            size: theme.fonts.user_interface_size.get(),
            active_weight: theme.fonts.active_document_tab_weight,
            room: TabRoom { minimum: f32::from(minimum.get()) - gap, maximum: f32::from(maximum.get()) - gap, around_label },
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_measurer.rs"]
mod tests;
