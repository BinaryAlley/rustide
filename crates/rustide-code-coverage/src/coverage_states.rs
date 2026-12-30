//! The states `code-coverage.results`, `code-coverage.risk-hotspots` and `code-coverage.file` (COVERAGE-120, COVERAGE-121).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{App, AppContext as _, Entity, Task};
use rustide_platform::PathDestination;
use rustide_user_interface::{CommandDispatcher, FileAccess, RegistrationError, SettingsRegistry, StatePart, StateRegistry, active_document, open_document};
use serde_json::{Value, json};

use crate::{
    class_names::method_name,
    coverage_line::CoverageLine,
    coverage_marks::CoverageMarks,
    coverage_results::{ClassCoverage, CoverageNumbers},
    coverage_service::{CoverageService, RunCoverage},
    coverage_settings::{ENABLED, SHOW_IN_EDITOR},
    coverage_view::CoverageView,
    member_measures::MemberMeasures,
    risk_hotspots::{Hotspot, HotspotLimits, score_text},
    run_reading::is_changed_since,
};

/// The name of the state of the results.
const RESULTS: &str = "code-coverage.results";

/// The name of the state of the hotspots.
const HOTSPOTS: &str = "code-coverage.risk-hotspots";

/// The name of the state of a file.
const FILE: &str = "code-coverage.file";

/// Returns the state of the results that `view` shows, with the part `part` of its classes. An agent gets nothing about classes in files whose text is closed
/// to it, neither their names nor their numbers.
fn results_state(view: &Entity<CoverageView>, part: StatePart, app: &App) -> Value {
    let view = view.read(app);
    let service = view.service().read(app);
    let told = view.told(app);
    let coverage = told.as_ref().map(|known| &known.run);
    let places = told.as_ref().and_then(|known| known.views.table.places.get(part.start()..)).unwrap_or_default();
    let items = places.iter().filter_map(|(assembly_index, class_index)| {
        let run = coverage?;
        let assembly = run.results.assemblies().get(*assembly_index)?;
        Some(class_state(&assembly.name, assembly.classes.get(*class_index)?, run, service))
    });
    let totals = told.as_ref().map(|known| known.views.table.totals);
    let choices = view.choices();
    json!({
        "isEnabled": SettingsRegistry::get(app, &ENABLED),
        "areMarksShown": SettingsRegistry::get(app, &SHOW_IN_EDITOR),
        "isRunning": service.is_running(),
        "noCoverageReason": service.failure(),
        "endedAt": coverage.map(|run| unix_seconds(run.ended_at)),
        "testCount": coverage.map(|run| run.test_count),
        "summary": totals.map(|known| {
            json!({ "assemblies": known.assemblies, "classes": known.classes, "files": known.files, "numbers": numbers_state(known.numbers) })
        }),
        "view": view.shown().name(),
        "grouping": choices.grouping.name(),
        "filter": choices.filter,
        "sorting": { "column": choices.sorting.column, "direction": choices.sorting.direction.name() },
        "hiddenClassCount": told.as_ref().map_or(0, |known| known.views.table.rows.hidden_count()),
        "classCount": totals.map_or(0, |known| known.classes),
        "firstClass": part.start(),
        "classes": part.read_items(items),
    })
}

/// Returns the entry of `class` of the assembly `assembly`.
fn class_state(assembly: &str, class: &ClassCoverage, run: &RunCoverage, service: &CoverageService) -> Value {
    let files: Vec<&Path> = class.files.iter().filter_map(|file| run.results.file(*file)).map(|file| file.path.as_path()).collect();
    json!({
        "assembly": assembly,
        "namespace": class.namespace(),
        "name": class.name,
        "files": files.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
        "numbers": numbers_state(class.numbers),
        "isFileChanged": files.iter().any(|path| service.is_changed(path)),
    })
}

/// Finds out in the background where the path of the file leads that the state of a file is about, before an agent reads it, and which files have changed. The
/// disk is asked only about a path that the agent may use by its name.
fn prepare_file(service: &Entity<CoverageService>, app: &mut App) -> Task<()> {
    let looking = look_for_changes(service, true, app);
    let access = FileAccess::now(app);
    let Some(path) = shown_file(service.read(app), app).filter(|shown| access.check(shown, None).is_ok()) else { return looking };
    let following = app.background_spawn(async move {
        let destination = PathDestination::of(&path);
        (path, destination)
    });
    let told = service.downgrade();
    app.spawn(async move |task_context| {
        looking.await;
        let (followed, destination) = following.await;
        if told.update(task_context, |this, _| this.note_destination(followed, destination)).is_err() {
            tracing::debug!("Rustide ended while a path was followed");
        }
    })
}

/// Returns the state of the hotspots that `view` lists, with the part `part` of them.
fn hotspots_state(view: &Entity<CoverageView>, part: StatePart, app: &App) -> Value {
    let view = view.read(app);
    let hotspots = view.told(app).map_or_default(|known| known.views.hotspots);
    let (choices, limits) = (view.hotspot_choices(), view.hotspot_choices().limits);
    let items = hotspots.hotspots().iter().skip(part.start()).map(|hotspot| hotspot_state(hotspot, limits));
    json!({
        "limits": { "cyclomaticComplexity": limits.cyclomatic, "crapScore": limits.crap, "npathComplexity": limits.npath },
        "hasMeasures": hotspots.has_measures(),
        "count": choices.count.name(),
        "filter": choices.filter,
        "foundCount": hotspots.found_count(),
        "methodCount": hotspots.hotspots().len(),
        "firstMethod": part.start(),
        "methods": part.read_items(items),
    })
}

/// Returns `hotspot` for a state, with what the commands call it and which of its measures are over `limits`.
pub(crate) fn hotspot_state(hotspot: &Hotspot, limits: HotspotLimits) -> Value {
    let MemberMeasures { cyclomatic, npath } = hotspot.measures;
    json!({
        "assembly": hotspot.assembly,
        "class": hotspot.class,
        "method": hotspot.member,
        "text": method_name(&hotspot.member),
        "cyclomaticComplexity": cyclomatic,
        "crapScore": score_text(hotspot.crap),
        "npathComplexity": npath,
        "isOverCyclomaticComplexity": cyclomatic > limits.cyclomatic,
        "isOverCrapScore": hotspot.crap > f64::from(limits.crap),
        "isOverNpathComplexity": npath > limits.npath,
    })
}

/// Returns `numbers` for a state.
pub(crate) fn numbers_state(numbers: CoverageNumbers) -> Value {
    json!({
        "coveredLines": numbers.covered_lines,
        "uncoveredLines": numbers.uncovered_lines(),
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

/// Checks whether somebody with `access` may be told of the file at `path`, by where it was found to lead. While nobody knows that, it counts as closed.
///
/// # Errors
///
/// Returns why not.
fn check_shown_file(service: &CoverageService, path: &Path, access: &FileAccess, app: &App) -> Result<(), String> {
    match service.destination(path) {
        Some(destination) => access.check_named_text(app, path, destination),
        None if open_document(app, path).is_some() => access.check_listed_text(app, path),
        None => access.check_told_file(path, None),
    }
}

/// Returns the state of the file that is chosen or active, with the part `part` of its lines.
fn file_state(service: &Entity<CoverageService>, marks: &Entity<CoverageMarks>, part: StatePart, app: &App) -> Value {
    let service = service.read(app);
    let path = shown_file(service, app);
    let access = FileAccess::now(app);
    // Of a file that is closed to it, an agent does not even learn that somebody has chosen it.
    let readable = path.as_ref().filter(|shown| access.is_unrestricted() || check_shown_file(service, shown, &access, app).is_ok());
    let found = readable.and_then(|shown| service.coverage().and_then(|run| Some((run, run.results.file_at(shown)?))));
    let is_changed = readable.is_some_and(|shown| service.is_changed(shown));
    let document = readable.and_then(|shown| marks.read(app).lines_of(shown));
    // A changed file has no lines that anything is known of (COVERAGE-041).
    let measured: Vec<CoverageLine> = match (found, document) {
        (Some((run, file)), None) if !is_changed => run.results.lines_of(file),
        (Some(_), None | Some(_)) | (None, _) => Vec::new(),
    };
    let line_count = document.map_or(measured.len(), |known| known.lines().len());
    // Only one of the two has lines.
    let on_disk = measured.iter().skip(part.start()).map(|line| (u64::from(line.line), line));
    let in_document = document
        .into_iter()
        .flat_map(|known| known.lines().iter().skip(part.start()))
        .map(|(line, known)| (u64::try_from(line.get()).unwrap_or(u64::MAX).saturating_add(1), known));
    let items = on_disk.chain(in_document).map(|(number, line)| {
        json!({
            "line": number,
            "kind": line.kind().name(),
            "hits": line.hits,
            "coveredBranches": line.covered_branches,
            "branches": line.branches,
        })
    });
    json!({
        "path": readable.map(|shown| shown.to_string_lossy()),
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
    let (chosen, already_changed, looked_at) = (shown_file(known, app), known.changed_files().clone(), Arc::clone(&run));
    let looking = app.background_spawn(async move {
        let paths = looked_at.results.files().iter().map(|file| &file.path);
        let wanted = paths.filter(|path| already_changed.get(path).is_none() && (!chosen_only || chosen.as_ref() == Some(*path)));
        wanted.filter(|path| is_changed_since(path, looked_at.tested_at)).cloned().collect::<Vec<PathBuf>>()
    });
    let told = service.downgrade();
    app.spawn(async move |task_context| {
        let changed = looking.await;
        let noted = told.update(task_context, |this, context| {
            // Another run may have ended meanwhile.
            if this.coverage().is_some_and(|now| Arc::ptr_eq(now, &run)) {
                for path in &changed {
                    this.note_changed(path, context);
                }
            }
        });
        if noted.is_err() {
            tracing::debug!("Rustide ended while files were looked at");
        }
    })
}

/// Looks which files have changed as [`look_for_changes`] does, and then makes what `view` tells the agent on whose behalf this is called.
fn prepare_view(service: &Entity<CoverageService>, view: &Entity<CoverageView>, app: &mut App) -> Task<()> {
    let (looking, prepared, origin) = (look_for_changes(service, false, app), view.clone(), CommandDispatcher::origin(app));
    app.spawn(async move |task_context| {
        looking.await;
        task_context.update(|later_app| CommandDispatcher::run_for(later_app, origin, |agent_app| CoverageView::prepare(&prepared, agent_app))).await;
    })
}

/// Registers the states of the results of `service`, which `view` shows in the window and `marks` in the open documents.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when one is registered already.
pub(crate) fn register_coverage_states(
    app: &mut App,
    service: &Entity<CoverageService>,
    view: &Entity<CoverageView>,
    marks: &Entity<CoverageMarks>,
) -> Result<(), RegistrationError> {
    let duplicate = |id| RegistrationError::DuplicateState { id };
    let read = view.clone();
    StateRegistry::register_long(
        app,
        RESULTS,
        "The code coverage of the last run of tests: whether it is taken when tests run, whether a run is going on, why the last run gave none, when the last run with results ended (in seconds since 1970, UTC), how many tests it had, the numbers of everything, and the classes, each with its assembly, its namespace, its files, its numbers of lines and branches, and whether one of its files has changed since the run. A partially covered line counts as covered. It also says what the window Code Coverage shows of them: the view, the grouping, the filter, the order, and how many classes the options hide there. The list here has all classes, whatever the window shows, but for an AI agent none that is written in a file whose text is closed to it, and no number counts such a class.",
        Rc::new(move |state_app, part| results_state(&read, part, state_app)),
    )
    .map_err(duplicate)?;
    let listed = view.clone();
    StateRegistry::register_long(
        app,
        HOTSPOTS,
        "The risk hotspots of the last run of tests with results: the methods that are over one of the limits for complexity, the worst first, as the window Code Coverage lists them. Each has its assembly, its class, the method as the commands ask for it, its name in the source (text), its cyclomatic complexity, its crap score, its NPath complexity, and which of them is over its limit. It also says the limits, whether the results have such measures at all, how many are listed at most, the filter, and how many methods there are, listed or not (foundCount). The commands code-coverage.set-hotspots-count, code-coverage.filter-hotspots and code-coverage.choose-hotspots-assembly change what is listed.",
        Rc::new(move |state_app, part| hotspots_state(&listed, part, state_app)),
    )
    .map_err(duplicate)?;
    let (measured, shown) = (service.clone(), marks.clone());
    StateRegistry::register_long(
        app,
        FILE,
        "The code coverage of one source file, that of the active document or the one that code-coverage.choose-file has chosen, which does not have to be open: each line that can run, with its number as the document has it now, whether it is covered, partially covered or uncovered, how often it ran, and how many of its branches were taken. A line whose text was changed since the run is not listed, and neither is any line of a file that was changed outside of the editor. For an AI agent a file that is closed to it is like one without results, and its path is not said.",
        Rc::new(move |state_app, part| file_state(&measured, &shown, part, state_app)),
    )
    .map_err(duplicate)?;
    for state in [RESULTS, HOTSPOTS] {
        let (of_results, prepared) = (service.clone(), view.clone());
        StateRegistry::set_preparation(app, state, Rc::new(move |prepare_app| prepare_view(&of_results, &prepared, prepare_app)));
    }
    let of_file = service.clone();
    StateRegistry::set_preparation(app, FILE, Rc::new(move |prepare_app| prepare_file(&of_file, prepare_app)));
    Ok(())
}
