//! Unit tests for [`WindowMoveWatch`] (DOCK-055), with windows that are never shown. They are told what Windows tells a window while the user moves it, and
//! the keys are held only for the thread of the test, so nothing happens to the desktop. Each test runs on a desktop of its own that nobody sees, because the
//! mouse and the keyboard that somebody uses meanwhile would let go of these keys or press others.
#![expect(
    unsafe_code,
    reason = "creating a window, telling it something and holding keys for a thread are calls into user32, which Rust can only make as unsafe code"
)]

use std::{
    cell::{Cell, RefCell},
    ptr,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::{
        Foundation::{GENERIC_ALL, HWND, RECT},
        System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop},
        UI::{
            Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState, VIRTUAL_KEY, VK_CONTROL, VK_LBUTTON},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, SendMessageW,
                WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_LBUTTONUP, WM_MOVING, WM_SIZING, WS_POPUP,
            },
        },
    },
    w,
};

use crate::{PointerState, TaskbarButtonWatch, WindowMove, WindowMoveWatch};

/// The longest that a test waits for something that comes by itself.
const LONGEST: Duration = Duration::from_secs(5);

/// How long a test listens for something that must not come.
const A_MOMENT: Duration = Duration::from_millis(300);

thread_local! {
    /// Whether this thread has left the desktop that the user sees.
    static HAS_LEFT: Cell<bool> = const { Cell::new(false) };
}

/// Takes this thread to a desktop that is never shown, where no real mouse and keyboard are. It has to come before the thread has a window. The desktop goes
/// with the last process that uses it.
fn leave_the_desktop() {
    if HAS_LEFT.replace(true) {
        return;
    }
    // SAFETY: the name is static, and the other pointers may be null.
    let desktop = unsafe { CreateDesktopW(w!("rustide-window-move-tests"), ptr::null(), ptr::null(), 0, GENERIC_ALL, ptr::null()) };
    // SAFETY: the desktop was just created or opened, and its handle is never closed. One that is null makes the call fail.
    let has_left = unsafe { SetThreadDesktop(desktop) };
    assert!(has_left != 0, "the thread cannot leave the desktop of the user");
}

/// Creates a window that is never shown.
fn create_window() -> HWND {
    leave_the_desktop();
    let (none, no_data) = (ptr::null_mut(), ptr::null());
    // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
    unsafe { CreateWindowExW(0, w!("STATIC"), w!("hidden"), WS_POPUP, 0, 0, 100, 100, none, none, none, no_data) }
}

/// Destroys `window`.
fn destroy(window: HWND) {
    // SAFETY: this thread created the window, and a handle that is no window any more makes the call fail.
    unsafe {
        DestroyWindow(window);
    }
}

/// Tells `window` the message `message`, which has no data, and returns once it has taken note of it.
fn tell(window: HWND, message: u32) {
    // SAFETY: the window belongs to this thread, and the message has no data.
    unsafe {
        SendMessageW(window, message, 0, 0);
    }
}

/// Tells `window` with `message` that it is at another place or has another size now, as the system does for each step of a move or of sizing.
fn tell_step(window: HWND, message: u32) {
    let mut rectangle = RECT { left: 10, top: 10, right: 110, bottom: 110 };
    // SAFETY: the window belongs to this thread, and the rectangle lives until the call returns.
    unsafe {
        SendMessageW(window, message, 0, (&raw mut rectangle).expose_provenance().cast_signed());
    }
}

/// Holds `key` down for this thread, or lets it go. The keys of the desktop stay as they are.
fn hold(key: VIRTUAL_KEY, is_held: bool) {
    leave_the_desktop();
    let mut keys = [0_u8; 256];
    // SAFETY: the call writes 256 bytes, which live until it returns.
    let is_read = unsafe { GetKeyboardState(keys.as_mut_ptr()) };
    if let Some(state) = keys.get_mut(usize::from(key)) {
        *state = if is_held { 0x80 } else { 0 };
    }
    // SAFETY: the call reads 256 bytes, which live until it returns.
    let is_set = unsafe { SetKeyboardState(keys.as_ptr()) };
    assert!(is_read != 0 && is_set != 0, "the keys of this thread cannot be set");
}

/// Lets this thread handle its messages until `is_done`, or until `limit` has passed.
fn handle_messages(limit: Duration, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() && start.elapsed() < limit {
        let mut message = MSG::default();
        // SAFETY: the message lives until the call returns, and only messages of this thread are taken.
        while unsafe { PeekMessageW(&raw mut message, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            // SAFETY: the message is the one that was just taken.
            unsafe {
                DispatchMessageW(&raw const message);
            }
        }
        // SAFETY: there is nothing to wait for but the next message, for 5 milliseconds at most.
        unsafe {
            MsgWaitForMultipleObjects(0, ptr::null(), 0, 5, QS_ALLINPUT);
        }
    }
}

/// A window with a watch that notes what it is told.
struct WatchedWindow {
    /// The window.
    window: HWND,
    /// What the watch has told.
    told: Rc<RefCell<Vec<WindowMove>>>,
    /// The watch, until it is dropped.
    watch: Option<WindowMoveWatch>,
}

impl WatchedWindow {
    /// Creates the window and the watch. No key is held.
    ///
    /// # Errors
    ///
    /// Returns why the window cannot be listened to.
    fn new() -> Result<Self, String> {
        hold(VK_LBUTTON, false);
        hold(VK_CONTROL, false);
        let window = create_window();
        let told: Rc<RefCell<Vec<WindowMove>>> = Rc::default();
        let noted = Rc::clone(&told);
        let watch = WindowMoveWatch::start(window, move |step| noted.borrow_mut().push(step)).map_err(|error| error.to_string())?;
        Ok(Self { window, told, watch: Some(watch) })
    }

    /// Begins a move with the left button.
    fn begin(&self) {
        hold(VK_LBUTTON, true);
        tell(self.window, WM_ENTERSIZEMOVE);
    }

    /// Moves the window one step.
    fn step(&self) {
        tell_step(self.window, WM_MOVING);
    }

    /// Ends the move by letting the left button go.
    fn release(&self) {
        hold(VK_LBUTTON, false);
        tell(self.window, WM_EXITSIZEMOVE);
    }

    /// Returns what was told since the last call, without the places, which are those of the desktop's pointer.
    fn told(&self) -> Vec<&'static str> {
        self.told.take().into_iter().map(name_of).collect()
    }
}

impl Drop for WatchedWindow {
    fn drop(&mut self) {
        destroy(self.window);
    }
}

/// Returns a name for `step` that says everything but the place.
const fn name_of(step: WindowMove) -> &'static str {
    match step {
        WindowMove::Moved(PointerState { is_control_held: false, .. }) => "moved",
        WindowMove::Moved(PointerState { is_control_held: true, .. }) => "moved with Ctrl",
        WindowMove::Ended(PointerState { is_control_held: false, .. }) => "ended",
        WindowMove::Ended(PointerState { is_control_held: true, .. }) => "ended with Ctrl",
        WindowMove::Cancelled => "cancelled",
    }
}

/// Covers DOCK-055: each step of the move is told, and that the user lets go.
#[test]
fn start_when_the_user_moves_the_window_should_tell_each_step_and_the_end() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");

    // Act
    watched.begin();
    let at_the_press = watched.told();
    watched.step();
    watched.step();
    let after_two_steps = watched.told();
    watched.release();

    // Assert
    assert_eq!((at_the_press, after_two_steps, watched.told()), (Vec::new(), vec!["moved", "moved"], vec!["ended"]));
}

/// Covers DOCK-055 and DOCK-027: what is held is told with each step and with the end, also when it changed since the step before.
#[test]
fn start_when_control_is_held_should_say_so_with_each_step_and_the_end() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");

    // Act
    watched.begin();
    hold(VK_CONTROL, true);
    watched.step();
    hold(VK_CONTROL, false);
    watched.step();
    hold(VK_CONTROL, true);
    watched.release();

    // Assert
    assert_eq!(watched.told(), ["moved with Ctrl", "moved", "ended with Ctrl"]);
}

/// Covers DOCK-055 and DOCK-027: the system sends nothing while the pointer rests, but the guides must go and come back with the key. Each change is told once.
#[test]
fn start_when_control_changes_while_the_pointer_rests_should_tell_each_change_once() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");
    watched.begin();
    watched.step();
    watched.told();

    for (is_held, expected) in [(true, "moved with Ctrl"), (false, "moved")] {
        // Act
        hold(VK_CONTROL, is_held);
        handle_messages(LONGEST, || !watched.told.borrow().is_empty());
        handle_messages(A_MOMENT, || false);

        // Assert
        assert_eq!(watched.told(), [expected], "Ctrl held: {is_held}");
    }
}

/// While neither the window nor a key changes, nothing is told, and neither is a key before the window has moved.
#[test]
fn start_when_nothing_changes_during_the_move_should_tell_nothing() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");

    // Act
    watched.begin();
    hold(VK_CONTROL, true);
    handle_messages(A_MOMENT, || false);
    let before_the_first_step = watched.told();
    watched.step();
    let at_the_step = watched.told();
    handle_messages(A_MOMENT, || false);

    // Assert
    assert_eq!((before_the_first_step, at_the_step, watched.told()), (Vec::new(), vec!["moved with Ctrl"], Vec::new()));
}

/// Covers DOCK-055: Esc ends a move while the left button is still down.
#[test]
fn start_when_the_move_ends_with_the_button_still_down_should_say_that_it_is_cancelled() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");
    watched.begin();
    watched.step();
    watched.told();

    // Act
    tell(watched.window, WM_EXITSIZEMOVE);

    // Assert
    assert_eq!(watched.told(), ["cancelled"]);
}

/// A press on the title bar, sizing at a border and a move with the keys of the system menu are no drags, so there is nothing to show guides for.
#[test]
fn start_when_the_window_is_not_dragged_should_tell_nothing() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");

    // Act
    watched.begin();
    watched.release();
    let after_a_press = watched.told();
    watched.begin();
    tell_step(watched.window, WM_SIZING);
    watched.release();
    let after_sizing = watched.told();
    tell(watched.window, WM_ENTERSIZEMOVE);
    watched.step();
    tell(watched.window, WM_EXITSIZEMOVE);
    let after_the_keys = watched.told();
    watched.begin();
    watched.step();
    watched.release();

    // Assert
    assert_eq!([after_a_press, after_sizing, after_the_keys], [const { Vec::<&str>::new() }; 3]);
    assert_eq!(watched.told(), ["moved", "ended"], "the drag after all that is told");
}

/// After a move nothing is left of it: neither does a key tell something, nor does the next move begin with anything of the last one.
#[test]
fn start_when_the_window_is_moved_twice_should_tell_both_moves_and_nothing_between() {
    for is_cancelled in [false, true] {
        // Arrange
        let watched = WatchedWindow::new().expect("the window can be listened to");
        watched.begin();
        watched.step();
        if is_cancelled {
            tell(watched.window, WM_EXITSIZEMOVE);
            hold(VK_LBUTTON, false);
        } else {
            watched.release();
        }
        let first = watched.told();

        // Act
        hold(VK_CONTROL, true);
        handle_messages(A_MOMENT, || false);
        let between = watched.told();
        hold(VK_CONTROL, false);
        watched.begin();
        watched.step();
        watched.release();

        // Assert
        assert_eq!(first, ["moved", if is_cancelled { "cancelled" } else { "ended" }]);
        assert_eq!((between, watched.told()), (Vec::new(), vec!["moved", "ended"]), "cancelled: {is_cancelled}");
    }
}

/// Dropping the watch in the middle of a move ends it at once, also for the keys.
#[test]
fn drop_when_the_window_is_being_moved_should_tell_nothing_more() {
    // Arrange
    let mut watched = WatchedWindow::new().expect("the window can be listened to");
    watched.begin();
    watched.step();
    let told_before = watched.told();

    // Act
    drop(watched.watch.take());
    watched.step();
    hold(VK_CONTROL, true);
    handle_messages(A_MOMENT, || false);
    watched.release();

    // Assert
    assert_eq!((told_before, watched.told()), (vec!["moved"], Vec::new()));
    assert_eq!(Rc::strong_count(&watched.told), 1, "what was to be called is let go");
}

/// The window may close while it is moved, for example because an agent docks it. The watch may be dropped long after that.
#[test]
fn start_when_the_window_goes_while_it_is_moved_should_tell_nothing_more() {
    // Arrange
    let mut watched = WatchedWindow::new().expect("the window can be listened to");
    watched.begin();
    watched.step();
    let told_before = watched.told();

    // Act
    destroy(watched.window);
    handle_messages(A_MOMENT, || false);
    drop(watched.watch.take());

    // Assert
    assert_eq!((told_before, watched.told()), (vec!["moved"], Vec::new()));
    assert_eq!(Rc::strong_count(&watched.told), 1, "what was to be called is let go");
}

/// What is called may end the watch, which is what happens when a step of the move closes the window.
#[test]
fn start_when_the_callback_ends_the_watch_should_let_the_callback_finish_and_call_it_no_more() {
    // Arrange
    let window = create_window();
    let kept: Rc<RefCell<Option<WindowMoveWatch>>> = Rc::default();
    let calls: Rc<RefCell<Vec<String>>> = Rc::default();
    let (ended, noted, own) = (Rc::clone(&kept), Rc::clone(&calls), "still here".to_owned());
    let watch = WindowMoveWatch::start(window, move |_| {
        drop(ended.borrow_mut().take());
        noted.borrow_mut().push(own.clone());
    });
    *kept.borrow_mut() = watch.ok();
    let was_kept = kept.borrow().is_some();

    // Act
    hold(VK_LBUTTON, true);
    tell(window, WM_ENTERSIZEMOVE);
    tell_step(window, WM_MOVING);
    tell_step(window, WM_MOVING);
    hold(VK_LBUTTON, false);
    tell(window, WM_EXITSIZEMOVE);
    destroy(window);

    // Assert
    assert!(was_kept, "the window can be listened to");
    assert_eq!(calls.borrow().as_slice(), ["still here"]);
    assert_eq!(Rc::strong_count(&calls), 1, "what was to be called is let go");
}

/// Two watches on one window, and one of another kind, do not get in each other's way.
#[test]
fn start_when_several_watch_a_window_should_tell_each_until_it_is_dropped() {
    // Arrange
    let mut watched = WatchedWindow::new().expect("the window can be listened to");
    let told_second: Rc<RefCell<Vec<WindowMove>>> = Rc::default();
    let noted = Rc::clone(&told_second);
    let second = WindowMoveWatch::start(watched.window, move |step| noted.borrow_mut().push(step)).expect("the window can be listened to");
    let other_kind = TaskbarButtonWatch::start(watched.window, || {}).expect("the window can be listened to");

    // Act
    watched.begin();
    watched.step();
    let both = (watched.told(), told_second.take().len());
    drop((watched.watch.take(), other_kind));
    watched.step();

    // Assert
    assert_eq!(both, (vec!["moved"], 1));
    assert_eq!((watched.told().len(), told_second.take().len()), (0, 1));
    drop(second);
}

#[test]
fn start_when_the_window_is_gone_or_of_another_thread_should_fail() {
    // Arrange
    let gone = create_window();
    destroy(gone);
    let here = create_window();
    let number = here.expose_provenance();

    // Act
    let is_refused_when_gone = WindowMoveWatch::start(gone, drop).is_err();
    let is_refused_elsewhere = thread::spawn(move || WindowMoveWatch::start(ptr::with_exposed_provenance_mut(number), drop).is_err()).join();
    let is_refused_here = WindowMoveWatch::start(here, drop).is_err();
    destroy(here);

    // Assert
    assert_eq!((is_refused_when_gone, is_refused_elsewhere.ok(), is_refused_here), (true, Some(true), false));
}

/// Something else may take the release out of the messages before the move of the system sees it. The drag is over all the same, and the system is told again,
/// so that the window does not go on following the pointer. The end that comes of it then is not told twice.
#[test]
fn start_when_the_release_never_reaches_the_move_should_end_the_drag_and_tell_the_system_again() {
    for is_message_seen in [true, false] {
        // Arrange
        let watched = WatchedWindow::new().expect("the window can be listened to");
        watched.begin();
        watched.step();
        watched.told();

        // Act
        hold(VK_LBUTTON, false);
        if is_message_seen {
            tell(watched.window, WM_LBUTTONUP);
        } else {
            handle_messages(LONGEST, || !watched.told.borrow().is_empty());
        }
        let told = watched.told();
        let is_told_again = is_release_waiting(watched.window) || !is_message_seen;
        tell(watched.window, WM_EXITSIZEMOVE);
        handle_messages(A_MOMENT, || false);

        // Assert
        assert_eq!((told, is_told_again), (vec!["ended"], true), "the message is seen: {is_message_seen}");
        assert_eq!(watched.told(), Vec::<&str>::new(), "the message is seen: {is_message_seen}");
    }
}

/// A release that belongs to no move, such as that of a click in the window, is none of the watch's business.
#[test]
fn start_when_the_button_is_let_go_without_a_move_should_tell_nothing() {
    // Arrange
    let watched = WatchedWindow::new().expect("the window can be listened to");

    // Act
    tell(watched.window, WM_LBUTTONUP);

    // Assert
    assert_eq!((watched.told(), is_release_waiting(watched.window)), (Vec::new(), false));
}

/// Takes a release of the left button out of the messages that wait for `window`, and returns whether there was one.
fn is_release_waiting(window: HWND) -> bool {
    let mut message = MSG::default();
    // SAFETY: the message lives until the call returns, and only messages of this thread are taken.
    unsafe { PeekMessageW(&raw mut message, window, WM_LBUTTONUP, WM_LBUTTONUP, PM_REMOVE) != 0 }
}
