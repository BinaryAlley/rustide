//! The [`MarkWords`] and [`LineTooltip`] types.

use std::{fmt, rc::Rc};

use gpui::SharedString;
use rustide_text::{LineIndex, TextVersion};

/// What a feature says beside the marks of one of its kinds, without making it part of the text ([`crate::TextSurface::set_mark_words`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkWords {
    /// What stands behind the end of the line in which a mark ends, small and gray, such as the time of the last step (DEBUGRUN-042).
    pub after_line: Option<SharedString>,
    /// The tooltip of the kind's icon in the margin ([`crate::TextMarkKind::margin_icon`]).
    pub icon_tooltip: Option<SharedString>,
    /// The tooltips of the kind's bars in the margin ([`crate::TextMarkKind::line_bar`]).
    pub bar_tooltip: Option<LineTooltip>,
}

/// Says what the tooltip of a bar beside a line is ([`MarkWords::bar_tooltip`]). It is asked only for the lines in view, with every
/// drawing.
#[derive(Clone)]
pub struct LineTooltip(Rc<dyn Fn(LineIndex, TextVersion) -> Option<SharedString>>);

impl LineTooltip {
    /// Creates tooltips with `text`, which returns that of a line in a version of the text. It returns `None` for a version that it knows nothing of, and must
    /// return at once.
    pub fn new(text: impl Fn(LineIndex, TextVersion) -> Option<SharedString> + 'static) -> Self {
        Self(Rc::new(text))
    }

    /// Returns the tooltip of `line` of the version `version` of the text.
    pub fn text(&self, line: LineIndex, version: TextVersion) -> Option<SharedString> {
        (self.0)(line, version)
    }
}

impl PartialEq for LineTooltip {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for LineTooltip {}

impl fmt::Debug for LineTooltip {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("LineTooltip").finish_non_exhaustive()
    }
}
