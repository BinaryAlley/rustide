//! Unit tests for [`NarrowTopBorder`] (DOCK-078), with windows that are never shown. They answer where they can be resized as a window of gpui does, and are
//! only asked, so nothing happens to the desktop.
#![expect(
    unsafe_code,
    reason = "creating a window, answering for it and asking it are calls into user32 and comctl32, which Rust can only make as unsafe code"
)]

use std::{ptr, thread};

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, HTCAPTION, HTCLIENT, HTTOP, HTTOPLEFT, SendMessageW, WM_NCHITTEST, WS_OVERLAPPEDWINDOW,
                WS_POPUP,
            },
        },
    },
    w,
};

use crate::{
    NarrowTopBorder,
    narrow_top_border::{is_on_border, pack, unpack},
};

/// Where the left and the upper edge of the window are: left of and above the first monitor, as on a second one.
const CORNER: (i32, i32) = (-300, -200);

/// How high the border of the system is, in pixels.
const SYSTEM_BORDER: i32 = 8;

/// Where a button of the title bar begins, which is no part of what moves the window here, counted from the left edge.
const BUTTON: i32 = 200;

/// Answers [`WM_NCHITTEST`] as a window of gpui does: the border first, however low the title bar is, and then what is there.
unsafe extern "system" fn answer_as_gpui(window: HWND, message: u32, first: WPARAM, second: LPARAM, _number: usize, _data: usize) -> LRESULT {
    if message != WM_NCHITTEST {
        // SAFETY: the message goes on as it came, as Windows asks for.
        return unsafe { DefSubclassProc(window, message, first, second) };
    }
    let (x, y) = unpack(second);
    let (from_left, from_top) = (x - CORNER.0, y - CORNER.1);
    let answer = match (from_top <= SYSTEM_BORDER, from_left <= 0) {
        (true, true) => HTTOPLEFT,
        (true, false) => HTTOP,
        (false, _) if from_left < BUTTON => HTCAPTION,
        (false, _) => HTCLIENT,
    };
    LRESULT::try_from(answer).unwrap_or_default()
}

/// Answers as a window whose title bar the system draws.
unsafe extern "system" fn answer_as_system(window: HWND, message: u32, first: WPARAM, second: LPARAM, _number: usize, _data: usize) -> LRESULT {
    // SAFETY: the message goes to the system as it came. What it goes past keeps nothing for a window without a text.
    unsafe { DefWindowProcW(window, message, first, second) }
}

/// Creates a window that is never shown and answers as one of gpui.
fn create_window() -> HWND {
    create_answering(WS_POPUP, answer_as_gpui)
}

/// Creates a window of the given `style` that is never shown, and that answers with `answer`.
fn create_answering(style: u32, answer: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT) -> HWND {
    let (none, no_data) = (ptr::null_mut(), ptr::null());
    // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
    let window = unsafe { CreateWindowExW(0, w!("STATIC"), w!("hidden"), style, CORNER.0, CORNER.1, 400, 300, none, none, none, no_data) };
    // SAFETY: the function has the signature that Windows calls, and gets no address.
    let is_heard = unsafe { SetWindowSubclass(window, Some(answer), 1, 0) };
    assert!(is_heard != 0, "the window cannot be made to answer");
    window
}

/// Destroys `window`.
fn destroy(window: HWND) {
    // SAFETY: this thread created the window, and a handle that is no window any more makes the call fail.
    unsafe {
        DestroyWindow(window);
    }
}

/// Returns what `window` says is `x` and `y` pixels from its upper left corner.
fn ask(window: HWND, x: i32, y: i32) -> Option<u32> {
    let point = pack(CORNER.0 + x, CORNER.1 + y)?;
    // SAFETY: the window belongs to this thread, and the message has a number for a point.
    u32::try_from(unsafe { SendMessageW(window, WM_NCHITTEST, 0, point) }).ok()
}

/// Covers DOCK-078: only the outermost pixels at the top resize the window, what is below is what the window has there, and the corner stays as it is.
#[test]
fn start_when_the_pointer_is_below_the_narrow_border_should_say_what_the_title_bar_has_there() {
    // Arrange
    let window = create_window();
    let cases = [
        ("the edge", 50, 0, HTTOP),
        ("the last pixel of the system's border", 50, SYSTEM_BORDER, HTCAPTION),
        ("a button at the same height", BUTTON + 10, SYSTEM_BORDER, HTCLIENT),
        ("below the system's border", 50, SYSTEM_BORDER + 1, HTCAPTION),
        ("the corner", 0, SYSTEM_BORDER, HTTOPLEFT),
    ];

    // Act
    let border = NarrowTopBorder::start(window, 3.0).expect("the window can be listened to");
    let answers = cases.map(|(case, x, y, _)| (case, ask(window, x, y)));

    // Assert
    assert_eq!(answers, cases.map(|(case, _, _, expected)| (case, Some(expected))));
    drop(border);
    destroy(window);
}

/// Covers DOCK-078: the title bar that the system draws, as that of a floating document, moves the window below the narrow border, too.
#[test]
fn start_when_the_system_draws_the_title_bar_should_leave_it_to_moving() {
    // Arrange
    let window = create_answering(WS_OVERLAPPEDWINDOW, answer_as_system);
    let before = ask(window, 50, 5);

    // Act
    let border = NarrowTopBorder::start(window, 3.0).expect("the window can be listened to");
    let answers = [0, 5].map(|y| ask(window, 50, y));

    // Assert
    assert_eq!((before, answers), (Some(HTTOP), [Some(HTTOP), Some(HTCAPTION)]));
    drop(border);
    destroy(window);
}

/// Covers DOCK-078: the window has its former border again once nobody wants the narrow one.
#[test]
fn drop_when_the_border_was_narrow_should_give_the_window_its_former_one() {
    // Arrange
    let window = create_window();
    let border = NarrowTopBorder::start(window, 3.0).expect("the window can be listened to");
    let narrow = ask(window, 50, SYSTEM_BORDER);

    // Act
    drop(border);

    // Assert
    assert_eq!((narrow, ask(window, 50, SYSTEM_BORDER)), (Some(HTCAPTION), Some(HTTOP)));
    destroy(window);
}

#[test]
fn start_when_the_window_is_gone_or_of_another_thread_should_fail() {
    // Arrange
    let gone = create_window();
    destroy(gone);
    let here = create_window();
    let number = here.expose_provenance();

    // Act
    let is_refused_when_gone = NarrowTopBorder::start(gone, 3.0).is_err();
    let is_refused_elsewhere = thread::spawn(move || NarrowTopBorder::start(ptr::with_exposed_provenance_mut(number), 3.0).is_err()).join();

    // Assert
    assert_eq!((is_refused_when_gone, is_refused_elsewhere.ok()), (true, Some(true)));
    destroy(here);
}

/// The window may close before the border is dropped.
#[test]
fn drop_when_the_window_is_gone_should_do_nothing() {
    // Arrange
    let window = create_window();
    let border = NarrowTopBorder::start(window, 3.0).expect("the window can be listened to");
    destroy(window);

    // Act
    drop(border);

    // Assert
    assert_eq!(ask(window, 50, SYSTEM_BORDER), Some(0), "a window that is gone answers nothing");
}

/// Covers DOCK-078: the border grows with the scale of the display.
#[test]
fn is_on_border_when_the_display_is_scaled_should_scale_the_border() {
    // Arrange
    let cases = [(96, 3), (144, 5), (192, 6), (288, 9)];

    for (dots_per_inch, height) in cases {
        // Act
        let [last, next] = [height - 1, height].map(|distance| is_on_border(distance, 3.0, dots_per_inch));

        // Assert
        assert_eq!((last, next), (true, false), "{dots_per_inch}");
    }
}

#[test]
fn pack_when_a_monitor_is_left_of_or_above_the_first_one_should_keep_the_sign() {
    for point in [(0, 0), (-1_920, 40), (3_000, -1_080), (i32::from(i16::MIN), i32::from(i16::MAX))] {
        // Act
        let packed = pack(point.0, point.1);

        // Assert
        assert_eq!(packed.map(unpack), Some(point));
    }
}

#[test]
fn pack_when_the_point_does_not_fit_in_a_message_should_return_none() {
    // Act
    let packed = [pack(40_000, 0), pack(0, i32::MIN)];

    // Assert
    assert_eq!(packed, [None, None]);
}
