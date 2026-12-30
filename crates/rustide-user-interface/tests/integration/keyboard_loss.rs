//! Integration tests for [`KeyboardLoss`].

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div,
};
use rustide_user_interface::KeyboardLoss;

/// A view with one part that takes the keyboard.
struct TypingView {
    /// The focus of the part.
    focus: FocusHandle,
    /// Tells when the part loses the keyboard.
    loss: KeyboardLoss,
    /// How often it was told.
    loss_count: usize,
}

impl Render for TypingView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        self.loss.follow(&focus, window, context, |this, _| this.loss_count += 1);
        div().size_full().track_focus(&focus)
    }
}

/// A window that shows the view, or nothing.
struct TypingRoom {
    /// The view, while it is here.
    shown: Option<Entity<TypingView>>,
}

impl Render for TypingRoom {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().children(self.shown.clone())
    }
}

/// Opens an active window that shows `view`.
fn open_room(context: &TestAppContext, view: &Entity<TypingView>) -> VisualTestContext {
    let shown = Some(view.clone());
    let mut opening = context.clone();
    let (_, opened) = opening.add_window_view(move |_, _| TypingRoom { shown });
    let mut window = opened.clone();
    window.update(|activated, _| activated.activate_window());
    window.run_until_parked();
    window
}

/// Lets the window `room` show `shown` in the place of what it shows.
fn show(room: &mut VisualTestContext, shown: Option<Entity<TypingView>>) {
    room.update(|window, app| {
        if let Some(Some(root)) = window.root::<TypingRoom>() {
            root.update(app, |typing_room, context| {
                typing_room.shown = shown;
                context.notify();
            });
        }
    });
    room.run_until_parked();
}

/// Gives the keyboard to `view` in the window `room` and takes it away again, and returns how often the view was told of a loss by that.
fn losses_by_leaving(room: &mut VisualTestContext, view: &Entity<TypingView>) -> usize {
    room.update(|window, app| {
        window.activate_window();
        let focus = view.read(app).focus.clone();
        window.focus(&focus, app);
    });
    room.run_until_parked();
    let before = room.read(|app| view.read(app).loss_count);
    room.update(Window::blur);
    room.run_until_parked();
    room.read(|app| view.read(app).loss_count) - before
}

/// Covers DOCWELL-067: whatever window the view is drawn in, it hears of the loss there, once for each.
#[test]
fn follow_when_the_view_goes_to_another_window_and_back_should_tell_of_each_loss() {
    // Arrange
    let mut context = TestAppContext::single();
    let view = context.new(|view_context| TypingView { focus: view_context.focus_handle(), loss: KeyboardLoss::default(), loss_count: 0 });
    let mut well = open_room(&context, &view);

    // Act
    let in_the_well = losses_by_leaving(&mut well, &view);
    show(&mut well, None);
    let mut floating = open_room(&context, &view);
    let while_floating = losses_by_leaving(&mut floating, &view);
    show(&mut floating, None);
    show(&mut well, Some(view.clone()));
    let back_in_the_well = losses_by_leaving(&mut well, &view);

    // Assert
    assert_eq!([in_the_well, while_floating, back_in_the_well], [1; 3]);
}

/// Covers DOCWELL-067: a view that has the keyboard when it goes to another window has lost it there, also when its old window closes at once.
#[test]
fn follow_when_the_old_window_closes_should_tell_of_the_loss_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let view = context.new(|view_context| TypingView { focus: view_context.focus_handle(), loss: KeyboardLoss::default(), loss_count: 0 });
    let mut floating = open_room(&context, &view);
    floating.update(|window, app| {
        let focus = view.read(app).focus.clone();
        window.focus(&focus, app);
    });
    floating.run_until_parked();
    let before = context.read(|app| view.read(app).loss_count);

    // Act
    floating.update(|window, _| window.remove_window());
    let _well = open_room(&context, &view);

    // Assert
    assert!(context.read(|app| view.read(app).loss_count) > before);
}
