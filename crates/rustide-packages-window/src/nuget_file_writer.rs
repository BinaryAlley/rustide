//! The [`NugetFileWriter`] type.

use gpui::{App, Subscription};
use rustide_text::EncodingDetection;
use rustide_user_interface::{FileAccess, OpenSolutionSaves, WaitingAccess};
use rustide_workspace::{NugetFiles, SolutionSaves};

use crate::project_file_writer::{CHANGE_NEEDS, UnsavedFiles, unusable};

/// Writes the NuGet configuration files that were changed (OPTNUGET-019), with what whoever wants that may do. It is made on the user interface thread, and
/// used on another one because it waits for the disk.
#[derive(Debug)]
pub(crate) struct NugetFileWriter {
    /// Which files may be used.
    access: FileAccess,
    /// What may still be done at the moment of writing.
    waiting: WaitingAccess,
    /// How files are written.
    saves: SolutionSaves,
}

impl NugetFileWriter {
    /// Returns the writer for whoever is behind what runs right now, with what has to be kept until it has written.
    pub(crate) fn now(app: &mut App) -> (Self, Vec<Subscription>) {
        let (waiting, following) = WaitingAccess::follow_with(app, CHANGE_NEEDS);
        (Self { access: FileAccess::now(app), waiting, saves: OpenSolutionSaves::now(app) }, following)
    }

    /// Returns how the encoding of a file is found out.
    pub(crate) fn detection(&self) -> EncodingDetection {
        self.saves.detection()
    }

    /// Checks that no file that `after` changes has unsaved changes in an editor.
    ///
    /// # Errors
    ///
    /// Returns which one has.
    pub(crate) fn check_saved(before: &NugetFiles, after: &NugetFiles, app: &App) -> Result<(), String> {
        let unsaved = UnsavedFiles::now(app);
        after.changes_since(before).try_for_each(|(file, _)| unsaved.check(&file.path))
    }

    /// Writes the files that differ in `after` from `before`, each in one piece. A file that is not any more as it was in `before` stays as it is, and those
    /// that were written until then get their former text back.
    ///
    /// # Errors
    ///
    /// Returns why nothing was written, as a sentence.
    pub(crate) fn write(&self, before: &NugetFiles, after: &NugetFiles) -> Result<(), String> {
        let mut written = Vec::new();
        for (file, earlier) in after.changes_since(before) {
            let result = self.access.place_to_write(&file.path).and_then(|place| {
                self.waiting.check_place(&place, false)?;
                self.saves.replace_text(&place, earlier, &file.text).map_err(|error| unusable(&file.path, &error))?;
                Ok(place)
            });
            match result {
                Ok(place) => written.push((place, file, earlier)),
                Err(reason) => {
                    for (place, taken_back, former) in written.into_iter().rev() {
                        if let Err(error) = self.saves.replace_text(&place, &taken_back.text, former) {
                            return Err(format!("{reason} An earlier part of the change stays: {}", unusable(&taken_back.path, &error)));
                        }
                    }
                    return Err(reason);
                }
            }
        }
        Ok(())
    }
}
