//! Unit tests for [`NativeWindow`], with windows that are never shown.
#![expect(unsafe_code, reason = "creating a window to move is a call into user32, which Rust can only make as unsafe code")]

use std::{io, num::NonZeroIsize, ptr};

use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetClientRect, GetForegroundWindow, GetWindowPlacement, HWND_TOP, IsWindowVisible, SW_SHOWMINNOACTIVE,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPLACEMENT, WS_CAPTION,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_THICKFRAME,
        },
    },
    w,
};

use super::{NativeWindow, taskbar_offset};

/// A window of Windows that is never shown, which goes when it is dropped.
struct HiddenWindow(HWND);

impl HiddenWindow {
    /// Creates a window with the frame of `style` at `bounds`.
    fn new(style: WINDOW_STYLE, bounds: RECT) -> Self {
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
        let window = unsafe {
            let (none, no_data) = (ptr::null_mut(), ptr::null());
            CreateWindowExW(0, w!("STATIC"), w!("hidden"), style, bounds.left, bounds.top, width, height, none, none, none, no_data)
        };
        Self(window)
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        // SAFETY: this thread created the window, and a handle that is no window any more makes the call fail.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

impl HasWindowHandle for HiddenWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let number = NonZeroIsize::new(self.0.expose_provenance().cast_signed()).ok_or(HandleError::Unavailable)?;
        // SAFETY: the window lives as long as `self`.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(number))) })
    }
}

/// Returns the middle of `rectangle`, along both axes.
const fn middle_of(rectangle: RECT) -> (i32, i32) {
    (i32::midpoint(rectangle.left, rectangle.right), i32::midpoint(rectangle.top, rectangle.bottom))
}

/// Covers QUESTION-031 and QUESTION-032: whatever frame Windows draws around a dialog, its content has the size asked for, and stands in the middle.
#[test]
fn center_content_over_when_called_should_give_the_content_its_size_in_the_middle_of_the_other_window() {
    let asking = HiddenWindow::new(WS_POPUP, RECT { left: 100, top: 120, right: 900, bottom: 720 });
    let over = NativeWindow::of(&asking).expect("the window is one of Windows");
    for style in [WS_POPUP, WS_POPUP | WS_CAPTION, WS_POPUP | WS_CAPTION | WS_THICKFRAME] {
        // Arrange
        let dialog = HiddenWindow::new(style, RECT { left: 0, top: 0, right: 300, bottom: 300 });
        let window = NativeWindow::of(&dialog).expect("the window is one of Windows");

        // Act
        let result = window.center_content_over(over, (0, 0), 336, 292);

        // Assert
        assert!(result.is_ok(), "style {style:#x}: {result:?}");
        let (_, content) = window.rectangles().expect("the window exists");
        assert_eq!((content.right - content.left, content.bottom - content.top), (336, 292), "style {style:#x}");
        assert_eq!(middle_of(content), (500, 420), "style {style:#x}");
        window.center_content_over(over, (40, -30), 336, 292).expect("the window exists");
        let (_, moved) = window.rectangles().expect("the window exists");
        assert_eq!(middle_of(moved), (540, 390), "style {style:#x}: beside the middle (GOTOALL-002)");
    }
}

#[test]
fn center_content_over_when_a_window_is_gone_should_fail() {
    // Arrange
    let bounds = RECT { left: 0, top: 0, right: 300, bottom: 300 };
    let (open, closed) = (HiddenWindow::new(WS_POPUP, bounds), HiddenWindow::new(WS_POPUP, bounds));
    let windows = [&open, &closed].map(NativeWindow::of);
    let [Some(open_window), Some(closed_window)] = windows else { panic!("the windows are ones of Windows: {windows:?}") };
    drop(closed);

    // Act
    let results = [open_window.center_content_over(closed_window, (0, 0), 100, 100), closed_window.center_content_over(open_window, (0, 0), 100, 100)];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
}

/// Where the windows of these tests are that count as shown: far from every monitor, so that nobody sees them, and not where Windows puts minimized windows.
/// Tests that run at the same time each have a place of their own.
const FAR_AWAY: i32 = -20_000;

/// Returns the square of 200 pixels whose top left corner is `down` pixels below the place of the windows that nobody sees.
const fn square(down: i32) -> RECT {
    RECT { left: FAR_AWAY, top: FAR_AWAY + down, right: FAR_AWAY + 200, bottom: FAR_AWAY + down + 200 }
}

impl HiddenWindow {
    /// Creates a window at `bounds` that counts as shown and is in front of those created before it. It never gets the keys.
    fn in_front(extra: WINDOW_EX_STYLE, bounds: RECT) -> Self {
        let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
        let style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | extra;
        // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
        let window = unsafe {
            let (none, no_data) = (ptr::null_mut(), ptr::null());
            CreateWindowExW(style, w!("STATIC"), w!("far away"), WS_POPUP, bounds.left, bounds.top, width, height, none, none, none, no_data)
        };
        // SAFETY: the window belongs to this thread, and the call takes numbers only.
        unsafe {
            SetWindowPos(window, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        Self(window)
    }

    /// Returns the window as the crate knows it.
    fn native(&self) -> Option<NativeWindow> {
        NativeWindow::of(self)
    }
}

/// Covers DOCK-055: the pointer is over the main window only where no other window covers it. The dragged window and that of the guides do not count.
#[test]
fn is_topmost_at_when_windows_lie_over_each_other_should_be_true_only_for_the_first_that_counts() {
    // Arrange
    let place = square(0);
    let main = HiddenWindow::in_front(0, place);
    let floating = HiddenWindow::in_front(0, RECT { right: place.left + 100, ..place });
    let dragged = HiddenWindow::in_front(0, place);
    let [main, floating, dragged] = [&main, &floating, &dragged].map(|window| window.native().expect("the window is one of Windows"));
    let (x, y) = (place.left + 50, place.top + 50);

    // Act
    let is_first = |window: NativeWindow, at_x: i32, besides: &[NativeWindow]| window.is_topmost_at(at_x, y, besides).ok();
    let cases = [
        ("the main window is covered by both", is_first(main, x, &[]), false),
        ("the dragged one is in front", is_first(dragged, x, &[]), true),
        ("the other one still covers it", is_first(main, x, &[dragged]), false),
        ("the other one is now the first", is_first(floating, x, &[dragged]), true),
        ("both are left out", is_first(main, x, &[dragged, floating]), true),
        ("beside the other one", is_first(main, x + 100, &[dragged]), true),
        ("beside all of them", is_first(main, x + 400, &[dragged]), false),
    ];

    // Assert
    for (case, is_topmost, expected) in cases {
        assert_eq!(is_topmost, Some(expected), "{case}");
    }
}

/// Covers DOCK-055: windows that nobody can see or point at do not cover the main window.
#[test]
fn is_topmost_at_when_the_other_window_cannot_be_pointed_at_should_look_behind_it() {
    // Arrange
    let place = square(1_000);
    let main = HiddenWindow::in_front(0, place);
    let _hidden = HiddenWindow::new(WS_POPUP, place);
    let _let_through = HiddenWindow::in_front(WS_EX_LAYERED | WS_EX_TRANSPARENT, place);
    let minimized = HiddenWindow::in_front(0, place);
    // SAFETY: the window belongs to this thread, and the call takes numbers only. It activates nothing.
    unsafe {
        ShowWindow(minimized.0, SW_SHOWMINNOACTIVE);
    }

    // Act
    let is_topmost = main.native().expect("the window is one of Windows").is_topmost_at(place.left + 50, place.top + 50, &[]);

    // Assert
    assert_eq!(is_topmost.ok(), Some(true));
}

/// The place of the content, not that of the frame, is what the places in a window count from.
#[test]
fn content_origin_when_the_window_has_a_frame_should_be_inside_it() {
    for style in [WS_POPUP, WS_POPUP | WS_CAPTION, WS_POPUP | WS_CAPTION | WS_THICKFRAME] {
        // Arrange
        let window = HiddenWindow::new(style, RECT { left: 300, top: 200, right: 700, bottom: 500 });

        // Act
        let origin = window.native().expect("the window is one of Windows").content_origin();

        // Assert
        let (x, y) = origin.expect("the window is there");
        let is_below_a_title_bar = y > 200;
        assert_eq!(is_below_a_title_bar, style != WS_POPUP, "{style:#x}: {x}, {y}");
        assert!((300..400).contains(&x) && (200..300).contains(&y), "{style:#x}: {x}, {y}");
    }
}

/// Covers DOCK-055: the window of the guides lies exactly over the panes, also on a monitor left of or above the first one.
#[test]
fn place_content_when_called_should_put_the_content_there_without_showing_or_activating_the_window() {
    for style in [WS_POPUP, WS_POPUP | WS_CAPTION | WS_THICKFRAME] {
        for (x, y) in [(640, 360), (-1_500, -700)] {
            // Arrange
            let hidden = HiddenWindow::new(style, RECT { left: 100, top: 100, right: 200, bottom: 200 });
            let window = hidden.native().expect("the window is one of Windows");

            // Act
            let result = window.place_content(x, y, 811, 433);

            // Assert
            let mut content = RECT::default();
            // SAFETY: the rectangle lives until the call returns.
            unsafe {
                GetClientRect(hidden.0, &raw mut content);
            }
            // SAFETY: the call takes the handle only.
            let is_visible = unsafe { IsWindowVisible(hidden.0) } != 0;
            // SAFETY: the call takes nothing.
            let is_in_front = unsafe { GetForegroundWindow() } == hidden.0;
            assert!(result.is_ok(), "{style:#x}: {result:?}");
            assert_eq!((window.content_origin().ok(), content.right, content.bottom), (Some((x, y)), 811, 433), "{style:#x}");
            assert_eq!((is_visible, is_in_front), (false, false), "{style:#x}");
        }
    }
}

#[test]
fn is_topmost_at_when_the_window_is_gone_should_fail_as_the_other_questions_do() {
    // Arrange
    let window = {
        let closed = HiddenWindow::new(WS_POPUP, square(2_000));
        closed.native().expect("the window is one of Windows")
    };

    // Act
    let errors = [
        window.is_topmost_at(FAR_AWAY, FAR_AWAY, &[]).err(),
        window.content_origin().err(),
        window.place_content(0, 0, 100, 100).err(),
        window.on_moved_by_user(|_| {}).err(),
    ];

    // Assert
    for (index, error) in errors.iter().enumerate() {
        assert!(error.as_ref().is_some_and(|found| found.kind() != io::ErrorKind::Unsupported), "{index}: {error:?}");
    }
}

/// Covers DOCK-055: nothing of the window of the guides is seen but the guides, so it has no border and no shadow. It is shown without taking the keys.
#[test]
fn remove_frame_and_show_inactive_when_called_should_leave_only_the_content_and_take_no_keys() {
    for style in [WS_POPUP, WS_CAPTION, WS_CAPTION | WS_THICKFRAME] {
        // Arrange
        let place = square(3_000);
        let shown = HiddenWindow::new(style, place);
        let window = shown.native().expect("the window is one of Windows");

        // Act
        let is_frame_gone = window.remove_frame();
        // SAFETY: the call takes the handle only.
        let is_shown_by_that = unsafe { IsWindowVisible(shown.0) } != 0;
        let is_shown = window.place_content(place.left, place.top, 200, 200).and_then(|()| window.show_inactive());

        // Assert
        let (around, content) = window.rectangles().expect("the window exists");
        let edges = |rectangle: RECT| (rectangle.left, rectangle.top, rectangle.right, rectangle.bottom);
        // SAFETY: the call takes the handle only.
        let is_visible = unsafe { IsWindowVisible(shown.0) } != 0;
        // SAFETY: the call takes nothing.
        let is_in_front = unsafe { GetForegroundWindow() } == shown.0;
        assert!(is_frame_gone.is_ok() && is_shown.is_ok(), "{style:#x}: {is_frame_gone:?}, {is_shown:?}");
        assert_eq!((edges(around), edges(content)), (edges(place), edges(place)), "{style:#x}");
        assert_eq!((is_shown_by_that, is_visible, is_in_front), (false, true, false), "{style:#x}");
    }
}

#[test]
fn remove_frame_and_show_inactive_when_the_window_is_gone_should_fail() {
    // Arrange
    let window = {
        let closed = HiddenWindow::new(WS_POPUP, square(4_000));
        closed.native().expect("the window is one of Windows")
    };

    // Act
    let results = [window.remove_frame(), window.show_inactive()];

    // Assert
    assert!(results.iter().all(Result::is_err), "{results:?}");
}

/// Covers DOCK-049 and DOCK-051: Windows puts a minimized window far outside of every monitor, which is no place to keep.
#[test]
fn is_minimized_when_the_window_is_minimized_or_not_should_say_so() {
    // Arrange
    let place = square(3_000);
    let (usual, minimized) = (HiddenWindow::in_front(0, place), HiddenWindow::in_front(0, place));
    // SAFETY: the window belongs to this thread, and the call takes numbers only. It activates nothing.
    unsafe {
        ShowWindow(minimized.0, SW_SHOWMINNOACTIVE);
    }
    let closed = HiddenWindow::new(WS_POPUP, place).native().expect("the window was one of Windows");

    // Act
    let are_minimized = [&usual, &minimized].map(|window| window.native().is_some_and(NativeWindow::is_minimized));

    // Assert
    assert_eq!(are_minimized, [false, true]);
    assert!(!closed.is_minimized(), "a window that is gone is not minimized");
}

/// Covers MAINWIN-051: a maximized window knows the place that it has when it no longer is. Exactly that one, so that it does not wander from start to start.
#[test]
fn place_restored_content_when_the_window_is_maximized_should_put_the_content_there_once_it_no_longer_is() {
    // Arrange
    let start = RECT { left: 10, top: 20, right: 700, bottom: 500 };
    let usual = HiddenWindow::new(WS_OVERLAPPEDWINDOW, start);
    let maximized = HiddenWindow::new(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE, start);
    let [usual_window, maximized_window] = [&usual, &maximized].map(|hidden| hidden.native().expect("the window is one of Windows"));
    usual_window.place_content(120, 90, 640, 480).expect("the window is there");
    let (expected, _) = usual_window.rectangles().expect("the window is there");

    // Act
    let result = maximized_window.place_restored_content(120, 90, 640, 480);

    // Assert
    let mut placement = WINDOWPLACEMENT { length: u32::try_from(size_of::<WINDOWPLACEMENT>()).expect("it is small"), ..WINDOWPLACEMENT::default() };
    // SAFETY: the structure lives until the call returns and says how large it is.
    unsafe {
        GetWindowPlacement(maximized.0, &raw mut placement);
    }
    // SAFETY: the call takes the handle only.
    let is_shown = unsafe { IsWindowVisible(maximized.0) } != 0;
    let restored = placement.rcNormalPosition;
    let (left, top) = taskbar_offset(expected).expect("there is a monitor");
    let edges = (restored.left + left, restored.top + top, restored.right + left, restored.bottom + top);
    assert!(result.is_ok(), "{result:?}");
    assert!(!is_shown);
    assert_eq!(edges, (expected.left, expected.top, expected.right, expected.bottom));
}

#[test]
fn place_restored_content_when_the_window_is_gone_should_fail() {
    // Arrange
    let window = {
        let closed = HiddenWindow::new(WS_OVERLAPPEDWINDOW, RECT { left: 0, top: 0, right: 100, bottom: 100 });
        closed.native().expect("the window is one of Windows")
    };

    // Act
    let result = window.place_restored_content(0, 0, 100, 100);

    // Assert
    assert!(result.is_err());
}
