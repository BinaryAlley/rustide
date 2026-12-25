//! The function [`processor_count`].

use std::num::NonZeroU32;

/// Returns how many logical processors the computer has in use, also those that this process may not run on.
pub fn processor_count() -> NonZeroU32 {
    system_count().and_then(NonZeroU32::new).unwrap_or(NonZeroU32::MIN)
}

/// Returns the number that Windows counts over all groups of processors.
#[cfg(windows)]
#[expect(clippy::unnecessary_wraps, reason = "the function of the other platforms does not always know the number")]
#[expect(unsafe_code, reason = "counting the processors is a call into kernel32, which Rust can only make as unsafe code")]
fn system_count() -> Option<u32> {
    use windows_sys::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount};

    // SAFETY: The call takes only a number and touches no memory of ours.
    Some(unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) })
}

/// Returns the number of processors that Linux lists as online, or the number that this process may use when there is no such list.
#[cfg(target_os = "linux")]
fn system_count() -> Option<u32> {
    use std::{fs, thread};

    use crate::process_meter::process_files::parse_processor_list;

    let list = fs::read_to_string("/sys/devices/system/cpu/online").ok();
    list.and_then(|text| parse_processor_list(&text)).or_else(|| u32::try_from(thread::available_parallelism().ok()?.get()).ok())
}

/// Returns the number of processors that macOS has online.
#[cfg(target_os = "macos")]
fn system_count() -> Option<u32> {
    use std::thread;

    u32::try_from(thread::available_parallelism().ok()?.get()).ok()
}
