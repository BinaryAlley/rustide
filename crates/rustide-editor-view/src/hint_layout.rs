//! The [`HintLayout`] type.

use std::ops::Range;

use gpui::{Font, Pixels, Window};
use rustide_user_interface::{HintPart, HintPartPlace};

use crate::reference_hint_button::hint_width;

/// What stands between two parts of the line (REFHINT-070).
const SEPARATOR: &str = " | ";

/// How wide the gap between a glyph and its text is, as a share of the glyph.
const GLYPH_GAP: f32 = 0.35;

/// What a press on a place of the line is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HintTarget {
    /// The number of references.
    Count,
    /// The part of a feature with this id.
    Part(&'static str),
}

/// Where the parts of the line of a hint stand, in pixels from its left edge (REFHINT-070).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HintLayout {
    /// The texts with where each begins.
    pub(crate) texts: Vec<(f32, String)>,
    /// The buttons, from left to right. The glyph of a part is at the beginning of its button.
    pub(crate) buttons: Vec<(HintTarget, Range<f32>)>,
}

impl HintLayout {
    /// Lays out `parts` around `text`, the number of references, in `font` with glyphs as wide as `glyph`.
    pub(crate) fn new(text: &str, parts: &[HintPart], font: &(Font, Pixels), glyph: f32, window: &Window) -> Self {
        Self::measured(text, parts, glyph, |measured| f32::from(hint_width(measured, font, window)))
    }

    /// Lays out as [`Self::new`] does, with `width` measuring a text.
    fn measured(text: &str, parts: &[HintPart], glyph: f32, width: impl Fn(&str) -> f32) -> Self {
        let mut layout = Self { texts: Vec::new(), buttons: Vec::new() };
        let mut left = 0.0;
        let at = |place: HintPartPlace| parts.iter().filter(move |part| part.place == place).map(Some);
        for part in at(HintPartPlace::Before).chain([None]).chain(at(HintPartPlace::After)) {
            if !layout.buttons.is_empty() {
                layout.texts.push((left, SEPARATOR.to_owned()));
                left += width(SEPARATOR);
            }
            let start = left;
            let shown = match part {
                Some(part) => {
                    left += glyph;
                    part.text.as_deref().inspect(|_| left += glyph * GLYPH_GAP)
                }
                None => Some(text),
            };
            if let Some(shown) = shown {
                layout.texts.push((left, shown.to_owned()));
                left += width(shown);
            }
            layout.buttons.push((part.map_or(HintTarget::Count, |known| HintTarget::Part(known.id)), start..left));
        }
        layout
    }

    /// Returns where `target` is, if the line has it.
    pub(crate) fn place_of(&self, target: HintTarget) -> Option<Range<f32>> {
        self.buttons.iter().find(|(known, _)| *known == target).map(|(_, place)| place.clone())
    }

    /// Returns what is at `x`.
    pub(crate) fn target_at(&self, x: f32) -> Option<HintTarget> {
        self.buttons.iter().find(|(_, place)| place.contains(&x)).map(|(target, _)| *target)
    }
}

#[cfg(test)]
#[path = "../tests/unit/hint_layout.rs"]
mod tests;
