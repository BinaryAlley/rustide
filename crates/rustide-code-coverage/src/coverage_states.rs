//! The states `code-coverage.results` and `code-coverage.file` (COVERAGE-120, COVERAGE-121).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{App, AppContext as _, Entity, Task};
use rustide_user_interface::{FileAccess, RegistrationError, SettingsRegistry, StatePart, StateRegistry, active_document};
use serde_json::{Value, json};

use crate::{
    coverage_line::CoverageLine,
    coverage_marks::CoverageMarks,
    coverage_results::{ClassCoverage, CoverageNumbers},
    coverage_service::{CoverageService, RunCoverage},
    coverage_settings::{ENABLED, SHOW_IN_EDITOR},
    run_reading::is_changed_since,
};

/// The name of the state of the results.
const RESULTS: &str = "code-coverage.results";

/// The name of the state of a file.
const FILE: &str = "code-coverage.file";

/// Returns the state of the results of `service`, with the part `part` of its classes.
fn results_state(service: &Entity<CoverageService>, part: StatePart, app: &App) -> Value {
    let service = service.read(app);
    let coverage = service.coverage();
    let classes =
        coverage.into_iter().flat_map(|run| run.results.assemblies()).flat_map(|assembly| assembly.classes.iter().map(move |class| (assembly, class)));
    let class_count: usize = coverage.map_or(0, |run| run.results.assemblies().iter().map(|assembly| assembly.classes.len()).sum());
    let access = FileAccess::now(app);
    let items = classes.skip(part.start()).filter_map(|(assembly, class)| Some(class_state(&assembly.name, class, coverage?, service, &access, app)));
    json!({
        "isEnabled": SettingsRegistry::get(app, &ENABLED),
        "areMarksShown": SettingsRegistry::get(app, &SHOW_IN_EDITOR),
        "isRunning": service.is_running(),
        "noCoverageReason": service.failure(),
        "endedAt": coverage.map(|run| unix_seconds(run.ended_at)),
        "testCount": coverage.map(|run| run.test_count),
        "summary": coverage.map(|run| {
            json!({
                "assemblies": run.results.assemblies().len(),
                "classes": class_count,
                "files": run.results.files().len(),
                "numbers": numbers_state(run.results.summary()),
            })
        }),
        "classCount": class_count,
        "firstClass": part.start(),
        "classes": part.read_items(items),
    })
}

/// Returns the entry of `class` of the assembly `assembly`. An agent does not read the name of one that is written in a file whose text is closed to it.
fn class_state(assembly: &str, class: &ClassCoverage, run: &RunCoverage, service: &CoverageService, access: &FileAccess, app: &App) -> Value {
    let files: Vec<&Path> = class.files().into_iter().filter_map(|file| run.results.file(file)).map(|file| file.path.as_path()).collect();
    let withheld = files.iter().find_map(|path| access.check_listed_text(app, path).err());
    let is_open = withheld.is_none();
    json!({
        "assembly": assembly,
        "namespace": is_open.then(|| class.namespace()),
        "name": is_open.then_some(&class.name),
        "withheld": withheld,
        "files": files.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
        "numbers": numbers_state(class.numbers),
        "isFileChanged": files.iter().any(|path| service.is_changed(path)),
    })
}

/// Returns `numbers` for a state.
fn numbers_state(numbers: CoverageNumbers) -> Value {
    json!({
        "coveredLines": numbers.covered_lines,
        "uncoveredLines": numbers.coverable_lines.saturating_sub(numbers.covered_lines),
        "coverableLines": numbers.coverable_lines,
        "totalLines": numbers.total_lines,
        "coveredBranches": numbers.covered_branches,
        "branches": numbers.branches,
    })
}

/// Returns `time` in seconds since the beginning of 1970, in UTC.
fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Returns the file that the state of a file is about: the one that was chosen, or else that of the active document.
fn shown_file(service: &CoverageService, app: &App) -> Option<PathBuf> {
    service.chosen_file().map(Path::to_path_buf).or_else(|| active_document(app).map(|entry| entry.path().to_path_buf()))
}

/// Returns the state of the file that is chosen or active, with the part `part` of its lines.
fn file_state(service: &Entity<CoverageService>, marks: &Entity<CoverageMarks>, part: StatePart, app: &App) -> Value {
    let service = service.read(app);
    let path = shown_file(service, app);
    let withheld = path.as_ref().and_then(|shown| FileAccess::now(app).check_listed_text(app, shown).err());
    let readable = path.as_ref().filter(|_| withheld.is_none());
    let found = readable.and_then(|shown| service.coverage().and_then(|run| Some((run, run.results.file_at(shown)?))));
    let is_changed = readable.is_some_and(|shown| service.is_changed(shown));
    let document = readable.and_then(|shown| marks.read(app).lines_of(shown));
    // A changed file has no lines that anything is known of (COVERAGE-041).
    let measured: Vec<CoverageLine> = match (found, document) {
        (Some((run, file)), None) if !is_changed => run.results.lines_of(file),
        (Some(_), None | Some(_)) | (None, _) => Vec::new(),
    };
    let line_count = document.map_or(measured.len(), |known| known.lines().len());
    let on_disk = measured.iter().map(|line| (u64::from(line.line), line));
    let in_document =
        document.into_iter().flat_map(|known| known.lines()).map(|(line, known)| (u64::try_from(line.get()).unwrap_or(u64::MAX).saturating_add(1), known));
    let items = on_disk.chain(in_document).skip(part.start()).map(|(number, line)| {
        json!({
            "line": number,
            "kind": line.kind().name(),
            "hits": line.hits,
            "coveredBranches": line.covered_branches,
            "branches": line.branches,
        })
    });
    json!({
        "path": path.as_ref().map(|shown| shown.to_string_lossy()),
        "withheld": withheld,
        "hasResults": found.is_some(),
        "isFileChanged": is_changed,
        "lineCount": line_count,
        "firstLine": part.start(),
        "lines": part.read_items(items),
    })
}

/// Looks in the background which files of the results have changed since the run, before an agent reads a state. `chosen_only` looks only at the file that the
/// state of a file is about.
fn look_for_changes(service: &Entity<CoverageService>, chosen_only: bool, app: &mut App) -> Task<()> {
    let known = service.read(app);
    let Some(run) = known.coverage().map(Arc::clone) else { return Task::ready(()) };
    let chosen = shown_file(known, app);
    let unchanged: Vec<PathBuf> = run
        .results
        .files()
        .iter()
        .map(|file| &file.path)
        .filter(|path| !known.is_changed(path) && (!chosen_only || chosen.as_ref() == Some(*path)))
        .cloned()
        .collect();
    let tested_at = run.tested_at;
    let looking = app.background_spawn(async move { unchanged.into_iter().filter(|path| is_changed_since(path, tested_at)).collect::<Vec<PathBuf>>() });
    let told = service.downgrade();
    app.spawn(async move |task_context| {
        let changed = looking.await;
        let noted = told.update(task_context, |this, context| {
            // Another run may have ended meanwhile.
            if this.coverage().is_some_and(|now| Arc::ptr_eq(now, &run)) {
                changed.iter().for_each(|path| this.note_changed(path, context));
            }
        });
        if noted.is_err() {
            tracing::debug!("Rustide ended while files were looked at");
        }
    })
}

/// Registers the two states of the results of `service`, which `marks` shows in the open documents.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when one is registered already.
pub(crate) fn register_coverage_states(app: &mut App, service: &Entity<CoverageService>, marks: &Entity<CoverageMarks>) -> Result<(), RegistrationError> {
    let duplicate = |id| RegistrationError::DuplicateState { id };
    let read = service.clone();
    StateRegistry::register_long(
        app,
        RESULTS,
        "The code coverage of the last run of tests: whether it is taken when tests run, whether a run is going on, why the last run gave none, when the last run with results ended (in seconds since 1970, UTC), how many tests it had, the numbers of everything, and the classes, each with its assembly, its namespace, its files, its numbers of lines and branches, and whether one of its files has changed since the run. A partially covered line counts as covered.",
        Rc::new(move |app, part| results_state(&read, part, app)),
    )
    .map_err(duplicate)?;
    let (read, shown) = (service.clone(), marks.clone());
    StateRegistry::register_long(
        app,
        FILE,
        "The code coverage of one source file, that of the active document or the one that code-coverage.choose-file has chosen, which does not have to be open: each line that can run, with its number as the document has it now, whether it is covered, partially covered or uncovered, how often it ran, and how many of its branches were taken. A line whose text was changed since the run is not listed, and neither is any line of a file that was changed outside of the editor.",
        Rc::new(move |app, part| file_state(&read, &shown, part, app)),
    )
    .map_err(duplicate)?;
    let (of_results, of_file) = (service.clone(), service.clone());
    StateRegistry::set_preparation(app, RESULTS, Rc::new(move |prepare_app| look_for_changes(&of_results, false, prepare_app)));
    StateRegistry::set_preparation(app, FILE, Rc::new(move |prepare_app| look_for_changes(&of_file, true, prepare_app)));
    Ok(())
}
