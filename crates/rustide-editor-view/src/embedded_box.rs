//! Boxes embedded between the lines of an editor: the editor decoration "embedded box" (PEEK-018), which the settings of a breakpoint are shown in.

use std::{fmt, rc::Rc};

use gpui::{
    AnyElement, AnyView, App, Context, FocusHandle, InteractiveElement as _, IntoElement as _, MouseDownEvent, ParentElement as _, Styled as _, Window, div, px,
};
use rustide_text::LineIndex;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, to_color};

use crate::{EditorView, EmbeddedStrip, editor_painter::EditorPaint, embedded_part::EmbeddedPart};

/// Takes over what the user has typed in an embedded box, or returns why the box has to stay. It is called while the editor of the box is updated, so it
/// neither reads nor changes that editor, and runs no command, since most of them do.
pub type EmbeddedBoxFinisher = Rc<dyn Fn(&mut App) -> Result<(), String>>;

/// A box that stands between the lines of an editor and holds what a feature draws: the editor decoration for a feature that shows controls there, and no
/// other text (PEEK-018). A feature that shows another file there embeds an [`EmbeddedEditor`](crate::EmbeddedEditor), which this one shares its room with.
///
/// # The contract
///
/// A feature provides:
///
/// - the view, which fills the box over its whole width, and the focus handle that the view tracks around everything in it;
/// - the line that the box stands below, its height with the strip, which is that of its content, and optionally a strip above it, which the feature draws;
/// - the moment: it shows the box with [`EditorView::embed_box`] and takes it away with [`EditorView::remove_embedded_box`]. One thing is embedded in an editor
///   at a time: a box takes the place of an embedded editor, whose peek view closes, and the other way round. A feature that observes the editor sees with
///   [`EditorView::embedded_box`] that its box is gone.
///
/// It gets in return:
///
/// - room between the lines: as many whole rows as the height takes at the zoom of the pane, below the row that shows the line, which stay with the line while
///   the text is edited. The box keeps its height in pixels when the text is zoomed, and gets another with [`EditorView::set_embedded_box_height`];
/// - the keyboard from the moment it is embedded: its focus handle gets the focus, unless something in the box has it already. A press in the box takes the
///   keyboard and a press in the text gives it back, and so does [`EditorView::set_keyboard_inside`]. When the box goes while it has the keyboard, the text
///   gets it;
/// - keys that are its own: the box is not inside the text, so no key that is bound for the text reaches the document while the box has the focus. A key that
///   is bound everywhere still runs its command; a feature that does not want that takes the action itself, in its view;
/// - one pane of a split editor: the box shows in the pane that has the focus when it is embedded, and the other pane has no room for it.
///
/// Embedding a box again whose view is there already moves it to the line and gives it the height and the strip, and leaves the keyboard, the pane and what the
/// text is scrolled to as they are.
///
/// It may rely on this: a box that is scrolled out of view is not drawn, unless it has the keyboard, and typing in the text costs what it cost without it.
///
/// A feature in whose box the user types gives [`EmbeddedBox::finish`] too. It is asked before something else takes the place of the box, and takes over what
/// is typed. When it returns a reason instead, the box stays, and whoever wanted its place gets the reason. It is not asked when the feature itself takes the
/// box away, nor when the document closes, which waits for nothing: a feature that wants to know of that observes the release of the editor.
#[derive(Clone)]
pub struct EmbeddedBox {
    /// What is drawn in the box.
    pub view: AnyView,
    /// The focus handle that the view tracks around everything in it.
    pub focus_handle: FocusHandle,
    /// The line of the editor that the box stands below.
    pub line: LineIndex,
    /// How high the box is with its strip, in pixels. The room is as many whole rows as it takes to hold that.
    pub height: f32,
    /// The strip above the box.
    pub strip: Option<EmbeddedStrip>,
    /// Ends what is under way in the box, when there can be something.
    pub finish: Option<EmbeddedBoxFinisher>,
}

impl fmt::Debug for EmbeddedBox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("EmbeddedBox").field("view", &self.view).field("line", &self.line).field("height", &self.height).finish_non_exhaustive()
    }
}

impl EditorView {
    /// Shows `embedded` below its line, in place of what was embedded before, gives it the keyboard, and scrolls no further than it takes to show the line and
    /// the box. A box that is there already only moves.
    ///
    /// # Errors
    ///
    /// Returns why nothing was embedded: the text of this editor is not open, or another box has to stay ([`EmbeddedBox::finish`]).
    pub fn embed_box(&mut self, embedded: EmbeddedBox, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.embedded_box().is_none_or(|known| known.view != embedded.view) {
            let line = embedded.line;
            self.embed_part(EmbeddedPart::Box(embedded), line, context)?;
            self.forget_peek();
            return Ok(());
        }
        let below = embedded.line;
        if let Some(EmbeddedPart::Box(known)) = self.embedded_part_mut() {
            *known = embedded;
        }
        self.move_embedded(below, &ActiveTheme::of(context).metrics)?;
        context.notify();
        Ok(())
    }

    /// Takes the embedded box away and returns it. The rows get their places back, and the text gets the keyboard when the box had it.
    pub fn remove_embedded_box(&mut self, context: &mut Context<'_, Self>) -> Option<EmbeddedBox> {
        self.embedded_box()?;
        match self.remove_part(context)? {
            EmbeddedPart::Box(embedded) => Some(embedded),
            EmbeddedPart::Editor(_) => None,
        }
    }

    /// Returns the box embedded in this editor.
    pub fn embedded_box(&self) -> Option<&EmbeddedBox> {
        self.embedded_part()?.as_box()
    }

    /// Makes the embedded box `height` pixels high with its strip, for content that grew or shrank. Without a box nothing changes.
    pub fn set_embedded_box_height(&mut self, height: f32, context: &mut Context<'_, Self>) {
        let Some(EmbeddedPart::Box(embedded)) = self.embedded_part_mut() else { return };
        embedded.height = height;
        self.fit_embedded(&ActiveTheme::of(context).metrics);
        // Rows below the view may be gone that this editor was scrolled to.
        self.scroll_top = self.scroll_top.min(self.last_scroll_top());
        self.note_top_row();
        self.settle_other_pane();
        context.notify();
    }

    /// Returns the embedded box with its strip and the margins beside it, over the text area and cut off where that ends and under
    /// the sticky lines (STICKY-010). It is no part of the text, so that the keys that are bound for the text are not bound in it. The wheel passes to the
    /// text.
    pub(crate) fn render_embedded_box(
        &self,
        paint: &EditorPaint,
        scroll_bar_width: f32,
        theme: &Theme,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let embedded = self.embedded_box()?;
        let geometry = &paint.geometry;
        let covered = paint.sticky_lines.rows.last().map_or(0.0, |row| row.top + geometry.line_height);
        let pane = self.held_pane();
        if pane != self.embedded_pane() {
            return None;
        }
        let place = self.drawn_room(geometry)?;
        // What has the keyboard stays there although nobody sees it: a key would go nowhere otherwise.
        if !place.is_in_view && !self.has_keyboard_inside() {
            return None;
        }
        let pressed = context.listener(move |view, _: &MouseDownEvent, _, press_context| view.set_keyboard_inside(true, press_context));
        let frame_line = || div().flex_none().h(px(theme.metrics.embedded_editor_frame.get())).bg(to_color(theme.colors.embedded_editor_frame));
        let strip = embedded.strip.as_ref().map(|strip| div().flex_none().h(px(strip.height)).child((strip.render)(window, context)));
        let shape = if self.peeked_comparison().is_some() {
            // Its texts scroll by themselves, and its buttons keep a press from what is around them.
            div().occlude().capture_any_mouse_down(pressed)
        } else {
            div().block_mouse_except_scroll().on_any_mouse_down(pressed)
        };
        let shown = shape
            .debug_selector(|| "editor-embedded-box".to_owned())
            .absolute()
            .top(px(place.top - covered))
            .left(px(geometry.text_left))
            .right_0()
            .h(px(place.height))
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.editor_surface))
            .children(strip)
            .child(frame_line())
            .child(div().flex_1().min_h_0().overflow_hidden().child(embedded.view.clone()))
            .child(frame_line())
            .children(self.render_embedded_edges(&theme.metrics, context));
        let margins = div().absolute().top(px(place.top - covered)).left_0().w(px(geometry.text_left)).h(px(place.height)).block_mouse_except_scroll();
        let beside = margins.on_any_mouse_down(Self::focusing(pane, context));
        let area = div().absolute().top(px(covered)).left_0().bottom_0().right(px(scroll_bar_width)).overflow_hidden();
        Some(area.child(beside).child(shown).into_any_element())
    }
}
