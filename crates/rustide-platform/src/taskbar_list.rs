//! What Windows calls the taskbar list: the functions that change the button of a window in the taskbar.

use std::{ffi::c_void, io};

use windows::Win32::{
    Foundation::{HWND, RPC_E_CHANGED_MODE},
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoUninitialize},
    UI::Shell::{ITaskbarList3, TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TaskbarList},
};

use crate::TaskbarProgress;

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

/// The permission of this thread to use components of Windows, which is given back when this is dropped.
struct ComponentUse {
    /// Whether there is something to give back.
    is_started_here: bool,
}

impl ComponentUse {
    /// Gets the permission. A thread that has it in another way already, such as one that the user interface toolkit has set up, keeps that.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when the thread cannot use components.
    fn start() -> io::Result<Self> {
        #[expect(unsafe_code, reason = "using components of Windows begins with a call that Rust can only make as unsafe code")]
        // SAFETY: the call takes no data. It is undone on the same thread, since this type stays inside `show_progress`.
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self { is_started_here: false });
        }
        result.ok()?;
        Ok(Self { is_started_here: true })
    }
}

impl Drop for ComponentUse {
    fn drop(&mut self) {
        if self.is_started_here {
            #[expect(unsafe_code, reason = "using components of Windows ends with a call that Rust can only make as unsafe code")]
            // SAFETY: the call in `start` succeeded on this thread, and every component got since then is gone.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/taskbar_list.rs"]
mod tests;
