//! What Windows calls the taskbar list: the functions that change the button of a window in the taskbar.

use std::{ffi::c_void, io};

use windows::Win32::{
    Foundation::HWND,
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    UI::Shell::{ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TaskbarList},
};

use crate::{TaskbarProgress, component_use::ComponentUse};

/// Shows `progress` on the button of the window `handle`, or nothing.
///
/// # Errors
///
/// Returns the error of Windows when there is no taskbar or it refuses.
#[expect(unsafe_code, reason = "the taskbar is reached through a component of Windows, which Rust can only call as unsafe code")]
pub(crate) fn show_progress(handle: *mut c_void, progress: Option<TaskbarProgress>) -> io::Result<()> {
    let _component_use = ComponentUse::start()?;
    let window = HWND(handle);
    let state = match progress {
        None => TBPF_NOPROGRESS,
        Some(TaskbarProgress::WithoutShare) => TBPF_INDETERMINATE,
        Some(TaskbarProgress::Share { has_failed: false, .. }) => TBPF_NORMAL,
        Some(TaskbarProgress::Share { has_failed: true, .. }) => TBPF_ERROR,
    };
    // SAFETY: this thread may use components until `_component_use` is dropped, which is after `taskbar`.
    let taskbar: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)? };
    // SAFETY: the call takes no data.
    unsafe {
        taskbar.HrInit()?;
    }
    // The state comes first: a value given while there is none would show for a moment as a share that has not failed.
    // SAFETY: the call takes numbers only, and fails for a handle that is no window any more.
    unsafe {
        taskbar.SetProgressState(window, state)?;
    }
    if let Some(TaskbarProgress::Share { completed, total, .. }) = progress {
        let whole = total.max(1);
        let number = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
        // SAFETY: as for the state.
        unsafe {
            taskbar.SetProgressValue(window, number(completed.min(whole)), number(whole))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/taskbar_list.rs"]
mod tests;
