//! The [`ClipboardView`] type, and what the Solution Explorer does with it.
//!
//! Whether Paste can run is asked again and again on the UI thread, and the clipboard can keep whoever reads it waiting. So its files are read in the
//! background whenever something else is there, and the UI thread looks only at what was found last (AGENTS.md rule 24).

use std::{path::Path, sync::Arc, time::Duration};

use gpui::{App, AppContext as _, ClipboardEntry, ClipboardItem, Context, Task};
use rustide_platform::{ClipboardMark, CopiedFiles};
use rustide_user_interface::{FileClipboard, FileClipboardInUse};

use crate::SolutionExplorer;

/// How long to wait between two looks at the mark of the clipboard, which is quick. No system tells a program in the background that it has changed.
const PAUSE: Duration = Duration::from_millis(250);

/// The files on the clipboard as they were seen last (FILEOP-122).
#[derive(Debug)]
pub(crate) struct ClipboardView {
    /// The mark that the clipboard had, and its files, if it held any.
    seen: Option<(ClipboardMark, Option<Arc<CopiedFiles>>)>,
    /// Looks at the clipboard.
    _watch: Task<()>,
}

impl ClipboardView {
    /// Creates the view, which is kept up to date as long as the Solution Explorer of `context` is there.
    pub(crate) fn new(context: &Context<'_, SolutionExplorer>) -> Self {
        let watch = context.spawn(async move |explorer, task_context| {
            loop {
                let Ok(changed) = explorer.update(task_context, |this, look_context| this.clipboard_view.changed(look_context)) else { return };
                if let Some((clipboard, mark)) = changed {
                    // The mark was read before the files, so when they change in between, the next look sees another one.
                    match task_context.background_spawn(async move { clipboard.files() }).await {
                        Ok(files) => {
                            let told = explorer.update(task_context, |this, see_context| {
                                this.clipboard_view.see(mark, files.map(Arc::new));
                                see_context.notify();
                            });
                            if told.is_err() {
                                return;
                            }
                        }
                        Err(error) => tracing::debug!(%error, "the clipboard could not be read now"),
                    }
                }
                task_context.background_executor().timer(PAUSE).await;
            }
        });
        Self { seen: None, _watch: watch }
    }

    /// Records that the clipboard with the mark `mark` holds `files`, or none.
    pub(crate) fn see(&mut self, mark: ClipboardMark, files: Option<Arc<CopiedFiles>>) {
        self.seen = Some((mark, files));
    }

    /// Returns the clipboard in use and its mark, when something else is there than was seen last.
    fn changed(&self, app: &App) -> Option<(Arc<dyn FileClipboard>, ClipboardMark)> {
        let clipboard = FileClipboardInUse::known(app)?;
        let mark = clipboard.mark();
        (self.seen.as_ref().map(|(seen, _)| *seen) != Some(mark)).then_some((clipboard, mark))
    }
}

impl SolutionExplorer {
    /// Returns whether there is a file or folder on the clipboard, as far as was seen, for which `is_wanted` says so.
    pub(crate) fn is_any_copied(&self, app: &App, is_wanted: impl Fn(&Path) -> bool) -> bool {
        match self.clipboard_view.seen.as_ref().and_then(|(_, files)| files.as_ref()) {
            Some(files) => files.paths.iter().any(|path| is_wanted(path)),
            None => files_without_a_desktop(app).is_some_and(|files| files.paths.iter().any(|path| is_wanted(path))),
        }
    }
}

/// Returns the files that the clipboard of gpui holds, when this program was handed no clipboard for files: it has no desktop then, so nothing waits. Whether
/// they were cut, that one does not say.
pub(crate) fn files_without_a_desktop(app: &App) -> Option<CopiedFiles> {
    if FileClipboardInUse::is_handed_in(app) {
        return None;
    }
    let entries = app.read_from_clipboard().map(ClipboardItem::into_entries).into_iter().flatten();
    let files = entries.filter_map(|entry| match entry {
        ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
        ClipboardEntry::String(_) | ClipboardEntry::Image(_) => None,
    });
    let paths: Vec<_> = files.flatten().collect();
    (!paths.is_empty()).then_some(CopiedFiles { paths, is_cut: false })
}
