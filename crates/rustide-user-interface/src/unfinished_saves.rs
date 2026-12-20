//! The [`UnfinishedSaves`] type.

use std::rc::Rc;

use gpui::{App, Global};
use rustide_platform::{SaveRecovery, TwoVersions, is_same_path};
use rustide_workspace::{OutputEntry, OutputText, RecoveredSave};
use serde_json::{Value, json};

use crate::{OutputService, RegistrationError, StateRegistry, version_choices::VersionChoices};

/// The name of the output that tells what became of the saves.
const OUTPUT_NAME: &str = "Files";

/// The state that lists them.
const STATE_ID: &str = "files.unfinished-saves";

/// What became of the saves that a crash or a power failure had cut off (FILECMD-042). Whoever finishes one reports it here, and the user finds it in the
/// output "Files" and an agent in the state `files.unfinished-saves`.
///
/// Closing the solution forgets them, except those of Rustide's own settings, which belong to no solution.
#[derive(Debug, Default)]
pub struct UnfinishedSaves {
    /// The saves, in the order in which they were found.
    saves: Vec<ReportedSave>,
    /// The output, once it is registered.
    output: Option<OutputText>,
}

/// A save that was reported.
#[derive(Debug)]
struct ReportedSave {
    /// What became of it.
    save: RecoveredSave,
    /// Whether it is one of Rustide's own settings.
    is_of_settings: bool,
}

impl Global for UnfinishedSaves {}

impl UnfinishedSaves {
    /// Takes note of what became of `save`, a file of the user. One that was reported before counts as it is now, and is only told again when that is something
    /// else.
    /// When the user has to choose one of two versions, they are asked at a quiet moment (FILECMD-043).
    pub fn report(app: &mut App, save: RecoveredSave) {
        if matches!(save.recovery, SaveRecovery::Changed(_)) {
            VersionChoices::add(app, &save);
        }
        app.default_global::<Self>().add(ReportedSave { save, is_of_settings: false });
    }

    /// Takes note of what became of `save`, the file with Rustide's settings.
    pub(crate) fn report_settings(app: &mut App, save: RecoveredSave) {
        app.default_global::<Self>().add(ReportedSave { save, is_of_settings: true });
    }

    /// Forgets the save whose two versions were `versions`, because the user has chosen one, and says what came of that as `line`.
    pub(crate) fn decide(app: &mut App, versions: &TwoVersions, line: &str) {
        let is_decided = |known: &ReportedSave| matches!(&known.save.recovery, SaveRecovery::Changed(open) if open.is_same_save(versions));
        app.default_global::<Self>().saves.retain(|known| !is_decided(known));
        Self::tell(app, line);
    }

    /// Writes `line` to the output.
    pub(crate) fn tell(app: &mut App, line: &str) {
        if let Some(output) = &app.default_global::<Self>().output {
            output.append([output_line(line)]);
        }
    }

    /// Forgets the saves of the user's files, as closing the solution does, whose outputs were just emptied.
    pub(crate) fn clear(app: &mut App) {
        VersionChoices::clear(app);
        if !app.has_global::<Self>() {
            return;
        }
        let this = app.global_mut::<Self>();
        this.saves.retain(|reported| reported.is_of_settings);
        this.write_all();
    }

    /// Writes a line about `reported`, unless the same was told already.
    fn add(&mut self, reported: ReportedSave) {
        let is_same_save = |known: &ReportedSave| {
            is_same_path(&known.save.temporary_path, &reported.save.temporary_path) && is_same_path(&known.save.target, &reported.save.target)
        };
        let entry = entry_of(&reported.save);
        match self.saves.iter_mut().find(|known| is_same_save(known)) {
            Some(known) if known.save.recovery == reported.save.recovery => return,
            Some(known) => *known = reported,
            None => self.saves.push(reported),
        }
        if let Some(output) = &self.output {
            output.append([entry]);
        }
    }

    /// Writes a line about every save.
    fn write_all(&self) {
        if let Some(output) = self.output.as_ref().filter(|_| !self.saves.is_empty()) {
            output.append(self.saves.iter().map(|reported| entry_of(&reported.save)));
        }
    }

    /// Returns the saves as the state `files.unfinished-saves`.
    fn state(app: &App) -> Value {
        let saves = app.try_global::<Self>().map_or(&[][..], |this| this.saves.as_slice());
        let entries = saves.iter().map(|reported| {
            let RecoveredSave { target, temporary_path, recovery } = &reported.save;
            json!({ "path": target.display().to_string(), "temporaryPath": temporary_path.display().to_string(), "result": result_name(recovery) })
        });
        Value::Array(entries.collect())
    }
}

/// Registers the output "Files" and the state `files.unfinished-saves`, which tell what became of saves that were cut off, and the question which of two
/// versions of a file is kept.
///
/// # Errors
///
/// Returns an error when the output or the state is already registered.
pub fn register_unfinished_saves(app: &mut App) -> Result<(), RegistrationError> {
    let output = OutputService::register(app, OUTPUT_NAME).map_err(|name| RegistrationError::DuplicateOutput { name })?;
    StateRegistry::register(
        app,
        STATE_ID,
        "The saves that a crash or a power failure had cut off and that were found since the solution was opened. Each has the path of its file, the temporaryPath where its new text was or still is, and its result: finished, when the file has the new text now; incomplete, when the new text was not written to its end; changed, when something else has changed the file since and the user has to choose; stillRunning, when another program is saving it right now; or failed. The output Files says the same in words, with the reason of a failure.",
        Rc::new(UnfinishedSaves::state),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let this = app.default_global::<UnfinishedSaves>();
    this.output = Some(output);
    this.write_all();
    VersionChoices::register(app)
}

/// Returns what the state calls `recovery`.
const fn result_name(recovery: &SaveRecovery) -> &'static str {
    match recovery {
        SaveRecovery::Finished | SaveRecovery::Gone => "finished",
        SaveRecovery::StillRunning => "stillRunning",
        SaveRecovery::Incomplete => "incomplete",
        SaveRecovery::Changed(_) => "changed",
        SaveRecovery::Failed { .. } => "failed",
    }
}

/// Returns the line of the output about `save`.
fn entry_of(save: &RecoveredSave) -> OutputEntry {
    let (file, temporary) = (save.target.display(), save.temporary_path.display());
    let text = match &save.recovery {
        SaveRecovery::Finished | SaveRecovery::Gone => format!("{file}: the last save was interrupted. It is finished now."),
        SaveRecovery::StillRunning => format!("{file}: another program is still saving this file. The new text is in {temporary}."),
        SaveRecovery::Incomplete => {
            format!(
                "{file}: the last save was interrupted before the new text was written to its end. The file was left as it is. The part that was written is in {temporary}."
            )
        }
        SaveRecovery::Changed(_) => {
            format!(
                "{file}: the last save was interrupted, and the file was changed since. It was left as it is. The text that was being saved is in {temporary}."
            )
        }
        SaveRecovery::Failed { reason } => {
            format!("{file}: the last save was interrupted and cannot be finished: {reason}. The text that was being saved is in {temporary}.")
        }
    };
    output_line(&text)
}

/// Returns `text` as a line of the output.
fn output_line(text: &str) -> OutputEntry {
    OutputEntry { text: format!("{text}\n"), project_number: None, message: None }
}

#[cfg(test)]
#[path = "../tests/unit/unfinished_saves.rs"]
mod tests;
