//! The function [`free_memory`].

use std::io;

/// Returns how many bytes of memory programs can still take before the computer has to write to its drive to make room.
///
/// That is what the system can give away at once, also what it uses only to keep files at hand. It can change at any moment, and a limit that somebody has set
/// for this process alone is not looked at.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell.
#[cfg(windows)]
#[expect(unsafe_code, reason = "asking for the free memory is a call into kernel32, which Rust can only make as unsafe code")]
pub fn free_memory() -> io::Result<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let size = u32::try_from(size_of::<MEMORYSTATUSEX>()).map_err(io::Error::other)?;
    let mut status = MEMORYSTATUSEX { dwLength: size, ..Default::default() };
    // SAFETY: The struct is valid and writable during the call, and says its size.
    let is_done = unsafe { GlobalMemoryStatusEx(&raw mut status) };
    // Windows promises no more than the page file and the memory have together, so the smaller number counts.
    if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(status.ullAvailPhys.min(status.ullAvailPageFile)) }
}

/// Returns how many bytes of memory programs can still take before the computer has to write to its drive to make room.
///
/// That is what the system can give away at once, also what it uses only to keep files at hand. It can change at any moment, and a limit that somebody has set
/// for this process alone is not looked at.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell.
#[cfg(target_os = "linux")]
pub fn free_memory() -> io::Result<u64> {
    use std::fs;

    use crate::process_meter::process_files::parse_available_memory;

    parse_available_memory(&fs::read("/proc/meminfo")?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// Returns how many bytes of memory programs can still take before the computer has to write to its drive to make room.
///
/// That is what the system can give away at once, also what it uses only to keep files at hand. It can change at any moment, and a limit that somebody has set
/// for this process alone is not looked at.
///
/// # Errors
///
/// Returns an error when the system does not tell.
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "asking for the free memory is a call into the kernel's interface, which Rust can only make as unsafe code")]
#[expect(deprecated, reason = "the libc crate points to another crate for this call, which would be one more dependency for a single function")]
pub fn free_memory() -> io::Result<u64> {
    use std::mem::MaybeUninit;

    use libc::{HOST_VM_INFO64, HOST_VM_INFO64_COUNT, KERN_SUCCESS, host_statistics64, mach_host_self, vm_statistics64};
    use rustix::param::page_size;

    let mut statistics = MaybeUninit::<vm_statistics64>::zeroed();
    let mut count = HOST_VM_INFO64_COUNT;
    // SAFETY: The call takes nothing and touches no memory of ours.
    let host = unsafe { mach_host_self() };
    // SAFETY: The buffer is valid and writable for the struct that belongs to what is asked for, and `count` is its size in the units of the call.
    let result = unsafe { host_statistics64(host, HOST_VM_INFO64, statistics.as_mut_ptr().cast(), &raw mut count) };
    if result != KERN_SUCCESS {
        return Err(io::Error::other("the free memory is unknown"));
    }
    // SAFETY: The struct has only numbers, for which zeros are valid too, and the call has filled it.
    let statistics = unsafe { statistics.assume_init() };
    let pages = u64::from(statistics.free_count).saturating_add(u64::from(statistics.inactive_count));
    Ok(pages.saturating_mul(u64::try_from(page_size()).map_err(io::Error::other)?))
}
