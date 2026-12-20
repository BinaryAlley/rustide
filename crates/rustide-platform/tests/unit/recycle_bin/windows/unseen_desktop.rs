//! Unit tests for [`UnseenDesktop`].
#![expect(unsafe_code, reason = "windows are made by calls into user32, which Rust can only make as unsafe code")]

use std::{
    ptr,
    sync::mpsc::channel,
    thread,
    time::{Duration, Instant},
};

use windows_sys::{
    Win32::UI::WindowsAndMessaging::{CreateWindowExW, DispatchMessageW, GetMessageW, IsWindow, MSG, WS_POPUP, WS_VISIBLE},
    w,
};

use crate::recycle_bin::windows::unseen_desktop::UnseenDesktop;

/// The longest that the test waits for the window to be gone.
const LONGEST: Duration = Duration::from_secs(20);

/// Covers FILEOP-053: a window on the desktop that nobody sees is closed, as the question of Windows is whether to delete something for good. One on another
/// such desktop, where something else goes to the recycle bin at the same time, does not count.
#[test]
fn close_windows_when_one_has_opened_should_close_it() {
    // Arrange
    let [desktop, other] = [(); 2].map(|()| UnseenDesktop::create().expect("there can be one more desktop"));
    let number = desktop.number();
    let before = desktop.close_windows();
    let (sender, receiver) = channel();
    let owner = thread::spawn(move || {
        UnseenDesktop::enter(number).expect("the thread has no window yet");
        let (none, no_data) = (ptr::null_mut(), ptr::null());
        // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
        let window = unsafe { CreateWindowExW(0, w!("STATIC"), w!("a question"), WS_POPUP | WS_VISIBLE, 0, 0, 100, 100, none, none, none, no_data) };
        sender.send(!window.is_null()).expect("the test waits");
        let start = Instant::now();
        let mut is_open = true;
        while is_open && start.elapsed() < LONGEST {
            let mut message = MSG::default();
            // SAFETY: the message lives until both calls return, and is one of this thread.
            unsafe {
                GetMessageW(&raw mut message, none, 0, 0);
            }
            // SAFETY: as before.
            unsafe {
                DispatchMessageW(&raw const message);
            }
            // SAFETY: the call takes any handle.
            is_open = unsafe { IsWindow(window) } != 0;
        }
        is_open
    });
    let is_created = receiver.recv().expect("the thread opens a window");

    // Act
    let is_seen_elsewhere = other.close_windows();
    let has_closed = desktop.close_windows();

    // Assert
    assert!(is_created && !before && !is_seen_elsewhere && has_closed);
    assert!(owner.join().is_ok_and(|is_open| !is_open), "the window is still there");
    assert!(!desktop.close_windows());
}
