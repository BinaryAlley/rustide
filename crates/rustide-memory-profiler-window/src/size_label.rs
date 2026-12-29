//! A text with sizes in it, whose tooltip has the exact numbers.

use gpui::{Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, div};
use rustide_user_interface::TooltipView;

use crate::numbers::{exact_size_text, size_text};

/// Returns `bytes` as a person reads them, with the exact number as the tooltip (MEMPROF-008). `id` is that of the element, which tests call it too.
pub(crate) fn size_label(id: impl Into<SharedString>, bytes: u64) -> Stateful<Div> {
    sizes_label(id, |write| write(bytes))
}

/// Returns the text that `text_of` makes with a function that writes a size, and as its tooltip the same text with the exact sizes (MEMPROF-008). `id` is that
/// of the element, which tests call it too.
pub(crate) fn sizes_label(id: impl Into<SharedString>, text_of: impl Fn(fn(u64) -> String) -> String) -> Stateful<Div> {
    let id = id.into();
    let selector = id.to_string();
    div().id(id).debug_selector(move || selector).child(text_of(size_text)).tooltip(TooltipView::builder(text_of(exact_size_text)))
}
