//! The function [`drop_in_background`].

use std::thread;

/// Drops `value`, which can have some gigabytes, on a thread of its own, because giving so much memory back takes a while.
///
/// `rustide-user-interface` has a function of the same name for values of the window, and neither can stand in for the other. That one waits until the
/// observers of the present update have let go of the value, and leaves it to gpui's background executor, whose end a test can wait for. The session has
/// neither: this crate does not know gpui, and its values are also dropped on threads that gpui knows nothing of.
pub(crate) fn drop_in_background<Value: Send + 'static>(value: Value) {
    if let Err(error) = thread::Builder::new().name("memory release".to_owned()).spawn(move || drop(value)) {
        // The value was dropped here with the closure.
        tracing::debug!(%error, "there is no thread to release memory on");
    }
}
