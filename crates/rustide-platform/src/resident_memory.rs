//! The resident memory of the current process, for the performance harness.

/// Returns how many bytes of the current process are resident in physical memory, or `None` on platforms whose reading is not implemented yet.
#[cfg(windows)]
#[expect(unsafe_code, reason = "reading the process working set is a call into psapi, which Rust can only make as unsafe code")]
pub fn resident_memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };

    let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS>()).ok()?;
    let mut counters = PROCESS_MEMORY_COUNTERS { cb: size, ..Default::default() };
    // SAFETY: GetCurrentProcess takes no arguments, touches no memory of ours and can be called from any thread.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: process is the pseudo handle of this process that does not have to be closed, counters is a valid writable struct for the size passed, and no
    // other thread reads counters during the call.
    let succeeded = unsafe { GetProcessMemoryInfo(process, &raw mut counters, size) };
    if succeeded == 0 { None } else { u64::try_from(counters.WorkingSetSize).ok() }
}

/// Returns how many bytes of the current process are resident in physical memory, or `None` on platforms whose reading is not implemented yet.
#[cfg(not(windows))]
pub const fn resident_memory_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
#[path = "../tests/unit/resident_memory.rs"]
mod tests;
