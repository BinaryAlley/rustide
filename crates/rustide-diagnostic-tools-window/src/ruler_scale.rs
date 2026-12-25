//! The [`RulerScale`] type: how the ruler is divided at a scale (DIAGTOOLS-022, DIAGTOOLS-131).

use crate::{session_time::SessionTime, time_view::TimeView};

/// How many pixels the labels are apart at least.
const LEAST_DISTANCE: f64 = 100.0;

/// The distances of the labels that there are, in milliseconds: 1, 2 and 5 times a power of ten up to 100 seconds, then what is round in minutes and hours.
const DISTANCES: [f64; 26] = [
    1.0,
    2.0,
    5.0,
    10.0,
    20.0,
    50.0,
    100.0,
    200.0,
    500.0,
    1_000.0,
    2_000.0,
    5_000.0,
    10_000.0,
    20_000.0,
    50_000.0,
    100_000.0,
    300_000.0,
    600_000.0,
    1_800_000.0,
    3_600_000.0,
    7_200_000.0,
    18_000_000.0,
    36_000_000.0,
    86_400_000.0,
    172_800_000.0,
    WEEK,
];

/// The longest distance, in milliseconds, which is as long as the longest view.
const WEEK: f64 = 604_800_000.0;

/// How many short marks divide the distance of two labels.
const DIVISIONS: f64 = 10.0;

/// How long a mark of the ruler is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkSize {
    /// One of the short marks.
    Short,
    /// The longer mark in the middle between two labels.
    Long,
    /// The line over the full height, which has the label.
    Full,
}

/// A mark of the ruler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RulerMark {
    /// The time that it marks.
    pub(crate) time: SessionTime,
    /// How long it is.
    pub(crate) size: MarkSize,
}

/// How the ruler is divided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RulerScale(f64);

impl RulerScale {
    /// Returns the division that fits a scale of `milliseconds_per_pixel`.
    pub(crate) fn at(milliseconds_per_pixel: f64) -> Self {
        let least = LEAST_DISTANCE * milliseconds_per_pixel;
        Self(DISTANCES.into_iter().find(|distance| *distance >= least).unwrap_or(WEEK))
    }

    /// Returns how many milliseconds two labels are apart.
    pub(crate) const fn label_distance(self) -> f64 {
        self.0
    }

    /// Returns the marks that are in `view`, from left to right.
    pub(crate) fn marks(self, view: &TimeView) -> Vec<RulerMark> {
        let distance = self.0 / DIVISIONS;
        let mut marks = Vec::new();
        let mut number = (view.start().milliseconds() / distance).ceil();
        while number * distance <= view.end().milliseconds() {
            let size = match number % DIVISIONS {
                rest if rest < 0.5 => MarkSize::Full,
                rest if (rest - DIVISIONS / 2.0).abs() < 0.5 => MarkSize::Long,
                _ => MarkSize::Short,
            };
            marks.push(RulerMark { time: SessionTime::from_milliseconds(number * distance), size });
            number += 1.0;
        }
        marks
    }
}

#[cfg(test)]
#[path = "../tests/unit/ruler_scale.rs"]
mod tests;
