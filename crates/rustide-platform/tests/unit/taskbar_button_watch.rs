//! Unit tests for [`TaskbarButtonWatch`] when its callback does something to it, with windows that are never shown.
#![expect(unsafe_code, reason = "creating a window and telling it something are calls into user32, which Rust can only make as unsafe code")]

use std::{cell::RefCell, ptr, rc::Rc};

use windows_sys::{
    Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, RegisterWindowMessageW, SendMessageW, WS_POPUP},
    },
    w,
};

use crate::TaskbarButtonWatch;

/// Creates a window that is never shown.
fn create_window() -> HWND {
    let (none, no_data) = (ptr::null_mut(), ptr::null());
    // SAFETY: the class exists in every process, the texts are static, and no pointer is kept.
    unsafe { CreateWindowExW(0, w!("STATIC"), w!("hidden"), WS_POPUP, 0, 0, 100, 100, none, none, none, no_data) }
}

/// Tells `window` that it has a button, and returns once it has taken note of it.
fn tell_created(window: HWND) {
    // SAFETY: the name is static.
    let message = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
    // SAFETY: the window belongs to this thread, and the message has no data.
    unsafe {
        SendMessageW(window, message, 0, 0);
    }
}

/// Destroys `window`.
fn destroy(window: HWND) {
    // SAFETY: this thread created the window, and a handle that is no window any more makes the call fail.
    unsafe {
        DestroyWindow(window);
    }
}

#[test]
fn start_when_the_callback_ends_the_watch_should_let_the_callback_finish_and_call_it_no_more() {
    // Arrange
    let window = create_window();
    let kept: Rc<RefCell<Option<TaskbarButtonWatch>>> = Rc::default();
    let calls: Rc<RefCell<Vec<String>>> = Rc::default();
    let (ended, noted, own) = (Rc::clone(&kept), Rc::clone(&calls), "still here".to_owned());
    let watch = TaskbarButtonWatch::start(window, move || {
        drop(ended.borrow_mut().take());
        noted.borrow_mut().push(own.clone());
    });
    *kept.borrow_mut() = watch.ok();
    let was_kept = kept.borrow().is_some();

    // Act
    tell_created(window);
    tell_created(window);
    destroy(window);

    // Assert
    assert!(was_kept, "the window can be listened to");
    assert_eq!(calls.borrow().as_slice(), ["still here"]);
    assert_eq!(Rc::strong_count(&calls), 1, "what was to be called is let go");
}

#[test]
fn start_when_several_listen_to_a_window_should_call_each_until_it_is_dropped() {
    // Arrange
    let window = create_window();
    let calls: Rc<RefCell<Vec<&str>>> = Rc::default();
    let listen = |name: &'static str| {
        let noted = Rc::clone(&calls);
        TaskbarButtonWatch::start(window, move || noted.borrow_mut().push(name)).expect("the window can be listened to")
    };
    let (first, second) = (listen("first"), listen("second"));

    // Act
    tell_created(window);
    let mut both = calls.take();
    both.sort_unstable();
    drop(first);
    tell_created(window);
    let one = calls.take();
    destroy(window);
    drop(second);

    // Assert
    assert_eq!((both.as_slice(), one.as_slice()), (["first", "second"].as_slice(), ["second"].as_slice()));
}
