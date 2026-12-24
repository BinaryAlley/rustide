//! The [`SplitterDrag`] type: a splitter that is pressed, and where the line that follows the pointer is (DOCK-019, DOCK-060).

use gpui::{Pixels, Point};

use crate::SplitAxis;

/// The least and the greatest size that a splitter can give to what it resizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SizeLimits {
    /// The least size.
    pub(crate) least: f32,
    /// The greatest size. Where it is below the least one, there is no room to resize anything.
    pub(crate) greatest: f32,
}

/// A splitter that the button is held on. What it resizes keeps its size until the button is released.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SplitterDrag {
    /// The axis that the splitter moves along.
    axis: SplitAxis,
    /// Whether what is resized comes before the splitter, so that it grows to the right or down.
    comes_first: bool,
    /// Where the press was.
    start: Point<Pixels>,
    /// The size of what is resized.
    size: f32,
    /// The size that it gets when the button is released now.
    next: f32,
    /// Between which sizes the line stays.
    limits: SizeLimits,
}

impl SplitterDrag {
    /// Creates the drag of a splitter that moves along `axis`, pressed at `start`, beside something of `size` that comes before it or not.
    pub(crate) const fn new(axis: SplitAxis, comes_first: bool, start: Point<Pixels>, size: f32, limits: SizeLimits) -> Self {
        Self { axis, comes_first, start, size, next: size, limits }
    }

    /// Returns the axis that the splitter moves along.
    pub(crate) const fn axis(&self) -> SplitAxis {
        self.axis
    }

    /// Returns the drag once the pointer is at `position`. The size changes by whole pixels, up to the limits, and not at all when the pointer moves by less
    /// than half a pixel along the axis or when there is no room between the limits.
    pub(crate) fn moved(self, position: Point<Pixels>) -> Self {
        let moved = position - self.start;
        let along = f32::from(if self.axis == SplitAxis::Row { moved.x } else { moved.y }).round();
        let SizeLimits { least, greatest } = self.limits;
        if along == 0.0 || greatest < least {
            return Self { next: self.size, ..self };
        }
        let grown = if self.comes_first { along } else { -along };
        Self { next: (self.size + grown).round().max(least).min(greatest), ..self }
    }

    /// Returns the size that what is resized gets when the button is released now, if that is another one than it has.
    pub(crate) fn new_size(&self) -> Option<f32> {
        (self.next.to_bits() != self.size.to_bits()).then_some(self.next)
    }

    /// Returns how far the line is from the splitter, to the right or down, once it is not at the same place.
    pub(crate) fn line_offset(&self) -> Option<f32> {
        self.new_size().map(|next| if self.comes_first { next - self.size } else { self.size - next })
    }
}

#[cfg(test)]
#[path = "../tests/unit/splitter_drag.rs"]
mod tests;
