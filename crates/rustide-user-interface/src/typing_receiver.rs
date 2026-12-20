//! The [`TypingReceiver`] type.

use std::{fmt, ops::Range, rc::Rc};

use gpui::{App, Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};

/// Takes a text that was typed.
type TextTaker = Rc<dyn Fn(&str, &mut App)>;

/// Gets what is typed while a [`crate::TextSurface`] has the focus, in place of the text, such as the letters of an incremental search (QUICKFIND-032). A
/// feature gives it to the surface with [`crate::TextSurface::set_typing_receiver`].
///
/// It gets text, not keys: a character that takes several keys comes once, when it is complete. What an input method composes meanwhile is shown by that
/// method. Keys without a character, such as Backspace, still do in the text what they always do.
pub struct TypingReceiver {
    /// What takes the text.
    receive: TextTaker,
    /// How long the text is that an input method composes, in UTF-16 units, while it does.
    composed_length: Option<usize>,
}

impl fmt::Debug for TypingReceiver {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TypingReceiver").field("composed_length", &self.composed_length).finish_non_exhaustive()
    }
}

impl TypingReceiver {
    /// Creates a receiver that gives each typed text to `receive`.
    pub fn new(receive: impl Fn(&str, &mut App) + 'static) -> Self {
        Self { receive: Rc::new(receive), composed_length: None }
    }
}

impl EntityInputHandler for TypingReceiver {
    fn text_for_range(&mut self, _: Range<usize>, _: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<'_, Self>) -> Option<UTF16Selection> {
        let end = self.composed_length.unwrap_or_default();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        self.composed_length.map(|length| 0..length)
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<'_, Self>) {
        self.composed_length = None;
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, context: &mut Context<'_, Self>) {
        self.composed_length = None;
        if !text.is_empty() {
            (Rc::clone(&self.receive))(text, context);
        }
    }

    fn replace_and_mark_text_in_range(&mut self, _: Option<Range<usize>>, new_text: &str, _: Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) {
        self.composed_length = (!new_text.is_empty()).then(|| new_text.encode_utf16().count());
    }

    fn bounds_for_range(&mut self, _: Range<usize>, element_bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        None
    }
}
