//! The scroll bars of the text (OUTPUT-004, OUTPUT-022).

use gpui::{App, Axis, Context, Div, Entity, InteractiveElement as _};
use rustide_theme::Theme;
use rustide_user_interface::{OutputService, ScrollBarSizes, ScrollExtent, ScrollMovement, ScrollSource, TextGeometry};

use crate::OutputWindow;

/// The text of the chosen output, as its scroll bars scroll it.
#[derive(Clone)]
struct ScrolledOutput {
    /// The outputs.
    service: Entity<OutputService>,
    /// Where the rows and columns are.
    geometry: TextGeometry,
}

impl ScrollSource<OutputWindow> for ScrolledOutput {
    fn extent(&self, axis: Axis, app: &App) -> Option<ScrollExtent> {
        let (shown, reading) = self.service.read(app).chosen_text();
        // Both bars are always drawn, also when everything is in view.
        Some(self.geometry.scroll_extent(axis, &reading, &shown))
    }

    fn scroll(&self, axis: Axis, movement: ScrollMovement, view: &mut OutputWindow, context: &mut Context<'_, OutputWindow>) -> bool {
        let mut has_moved = false;
        view.change_reading(context, |changed, snapshot| has_moved = self.geometry.scroll_text(axis, movement, changed, snapshot));
        has_moved
    }
}

impl OutputWindow {
    /// Returns the two scroll bars at the sides of the text area of `geometry`.
    pub(crate) fn render_scroll_bars(&mut self, geometry: &TextGeometry, theme: &Theme, context: &Context<'_, Self>) -> [Div; 2] {
        let sizes = ScrollBarSizes::of_texts(&theme.metrics);
        self.vertical_bar.set_sizes(sizes);
        self.horizontal_bar.set_sizes(sizes);
        let source = ScrolledOutput { service: self.service.clone(), geometry: *geometry };
        let vertical = self.vertical_bar.render(&source, "output-vertical-scroll-bar", |shown: &mut Self| &mut shown.vertical_bar, theme, context);
        let horizontal = self.horizontal_bar.render(&source, "output-horizontal-scroll-bar", |shown: &mut Self| &mut shown.horizontal_bar, theme, context);
        // The bars keep their presses to themselves, but these give the window the focus like all others in it (SCROLLBAR-014).
        [(Axis::Vertical, vertical), (Axis::Horizontal, horizontal)].map(|(axis, bar)| {
            let take_focus = context.listener(|this, _, window, press_context| window.focus(&this.focus_handle, press_context));
            geometry.place_scroll_bar(axis, bar, sizes).capture_any_mouse_down(take_focus)
        })
    }
}
