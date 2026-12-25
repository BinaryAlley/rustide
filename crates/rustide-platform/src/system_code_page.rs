//! Which encoding the operating system is set up for.

#[cfg(windows)]
use windows_sys::Win32::Globalization::GetACP;

/// Returns the number of the active code page of Windows, in which programs from before Unicode write their files, or `None` when it does not tell.
#[cfg(windows)]
pub fn system_code_page() -> Option<u32> {
    #[expect(unsafe_code, reason = "asking for the active code page is a call into kernel32, which Rust can only make as unsafe code")]
    // SAFETY: the function takes nothing and only returns a number.
    let number = unsafe { GetACP() };
    (number != 0).then_some(number)
}

/// Returns `None`: this system has no code pages, and its programs write UTF-8.
#[cfg(not(windows))]
pub const fn system_code_page() -> Option<u32> {
    None
}
