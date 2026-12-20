//! The [`DeletionListener`] type.
#![expect(
    unsafe_code,
    trivial_casts,
    clippy::ref_as_ptr,
    clippy::inline_always,
    reason = "a macro of the crate `windows` writes all this to make a type that Windows can call, and the texts of the shell have to be given back"
)]

use std::{path::PathBuf, sync::Arc};

use parking_lot::Mutex;
use windows::{
    Win32::{
        Foundation::E_ABORT,
        System::Com::CoTaskMemFree,
        UI::Shell::{IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE},
    },
    core::{HRESULT, PCWSTR, Ref, Result as ComponentResult, implement},
};

/// What the shell has said about an item.
#[derive(Debug, Default, Clone)]
pub(super) struct ShellReport {
    /// Whether there is a recycle bin for the item, once it was looked at.
    pub(super) has_bin: Option<bool>,
    /// Where the item is now, when it went to the recycle bin.
    pub(super) place: Option<PathBuf>,
    /// Whether nobody waits for the shell any more, so that it must not begin with the item.
    pub(super) is_given_up: bool,
}

/// Listens to what the shell does, and stops it before an item that has no recycle bin.
#[implement(IFileOperationProgressSink)]
pub(super) struct DeletionListener {
    /// What it has said.
    report: Arc<Mutex<ShellReport>>,
    /// Whether the item is only looked at and the deletion stopped in any case.
    is_question: bool,
}

impl DeletionListener {
    /// Creates one that writes into `report`. With `is_question` the item is only looked at.
    pub(super) const fn new(report: Arc<Mutex<ShellReport>>, is_question: bool) -> Self {
        Self { report, is_question }
    }
}

impl IFileOperationProgressSink_Impl for DeletionListener_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Ref<'_, IShellItem>) -> ComponentResult<()> {
        let has_bin = flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned() != 0;
        let mut report = self.report.lock();
        report.has_bin = Some(has_bin);
        if has_bin && !self.is_question && !report.is_given_up { Ok(()) } else { Err(E_ABORT.into()) }
    }

    fn PostDeleteItem(&self, _flags: u32, _item: Ref<'_, IShellItem>, _result: HRESULT, new_item: Ref<'_, IShellItem>) -> ComponentResult<()> {
        // There is no new item when the old one was deleted for good.
        self.report.lock().place = new_item.as_ref().and_then(|item| path_of(item).ok());
        Ok(())
    }

    fn StartOperations(&self) -> ComponentResult<()> {
        Ok(())
    }

    fn FinishOperations(&self, _result: HRESULT) -> ComponentResult<()> {
        Ok(())
    }

    fn PreRenameItem(&self, _flags: u32, _item: Ref<'_, IShellItem>, _name: &PCWSTR) -> ComponentResult<()> {
        Ok(())
    }

    fn PostRenameItem(&self, _flags: u32, _item: Ref<'_, IShellItem>, _name: &PCWSTR, _result: HRESULT, _new_item: Ref<'_, IShellItem>) -> ComponentResult<()> {
        Ok(())
    }

    fn PreMoveItem(&self, _flags: u32, _item: Ref<'_, IShellItem>, _folder: Ref<'_, IShellItem>, _name: &PCWSTR) -> ComponentResult<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _flags: u32,
        _item: Ref<'_, IShellItem>,
        _folder: Ref<'_, IShellItem>,
        _name: &PCWSTR,
        _result: HRESULT,
        _new_item: Ref<'_, IShellItem>,
    ) -> ComponentResult<()> {
        Ok(())
    }

    fn PreCopyItem(&self, _flags: u32, _item: Ref<'_, IShellItem>, _folder: Ref<'_, IShellItem>, _name: &PCWSTR) -> ComponentResult<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _flags: u32,
        _item: Ref<'_, IShellItem>,
        _folder: Ref<'_, IShellItem>,
        _name: &PCWSTR,
        _result: HRESULT,
        _new_item: Ref<'_, IShellItem>,
    ) -> ComponentResult<()> {
        Ok(())
    }

    fn PreNewItem(&self, _flags: u32, _folder: Ref<'_, IShellItem>, _name: &PCWSTR) -> ComponentResult<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _flags: u32,
        _folder: Ref<'_, IShellItem>,
        _name: &PCWSTR,
        _template: &PCWSTR,
        _attributes: u32,
        _result: HRESULT,
        _new_item: Ref<'_, IShellItem>,
    ) -> ComponentResult<()> {
        Ok(())
    }

    fn UpdateProgress(&self, _total: u32, _done: u32) -> ComponentResult<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> ComponentResult<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> ComponentResult<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> ComponentResult<()> {
        Ok(())
    }
}

/// Returns the path of `item`.
///
/// # Errors
///
/// Returns the error of Windows when it is not in the file system.
fn path_of(item: &IShellItem) -> ComponentResult<PathBuf> {
    // SAFETY: the call takes a number only.
    let text = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
    // SAFETY: the text ends with zero and belongs to this function until it is given back below.
    let path = PathBuf::from(unsafe { text.to_hstring() }.to_os_string());
    // SAFETY: the text was allocated for this call and is not used any more.
    unsafe {
        CoTaskMemFree(Some(text.0.cast_const().cast()));
    }
    Ok(path)
}

#[cfg(test)]
#[path = "../../../tests/unit/recycle_bin/windows/deletion_listener.rs"]
mod tests;
