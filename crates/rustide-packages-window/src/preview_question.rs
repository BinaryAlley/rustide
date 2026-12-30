//! The question whether a change of packages is made as the preview shows it (NUGET-034).

use std::path::Path;

use gpui::{App, size};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::PackageEffect;
use rustide_user_interface::{Question, QuestionAnswer, QuestionCheckBox, QuestionItem, QuestionKind, QuestionLook, SettingsRegistry, to_pixels};
use rustide_workspace::PackageFileNote;

use crate::{
    packages_view_commands::{SHOW_PREVIEW, TOGGLE_PREVIEW},
    planned_change::PlannedChange,
    project_file_writer::{CHANGE_NEEDS, file_name},
};

/// The answer that makes the change.
pub(crate) const APPLY: QuestionAnswer = QuestionAnswer { id: "apply", permissions: CHANGE_NEEDS, is_default: true, is_way_out: false };

/// The answer after which nothing is changed.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether a change of packages is made.
pub(crate) const PREVIEW_CHANGES: QuestionKind = QuestionKind {
    id: "packages.preview-changes",
    description: "Whether packages are changed as the preview shows it.",
    answers: &[APPLY, CANCEL],
    user_only: None,
};

/// How the dialog looks.
pub(crate) const PREVIEW_LOOK: QuestionLook = QuestionLook {
    size: |theme| size(to_pixels(theme.metrics.packages_preview_width), to_pixels(theme.metrics.packages_preview_height)),
    can_copy: true,
    check_box: Some(QuestionCheckBox { label: "Don't show this again", command: TOGGLE_PREVIEW, is_checked: is_switched_off }),
};

/// Returns the question about a change that `origin` wants: each of `parts` is what changes in one project, the effects that this leads to, and what else there
/// is to know (NUGET-098).
pub(crate) fn preview_question<'part>(
    origin: CommandOrigin,
    parts: impl IntoIterator<Item = (&'part PlannedChange, &'part [PackageEffect], &'part [PackageFileNote])>,
) -> Question {
    let items_of = |(plan, effects, notes): (&PlannedChange, &[PackageEffect], &[PackageFileNote])| {
        let needs = plan.reading_needs();
        project_items(plan, effects, notes).into_iter().map(move |item| item.guarded(needs.clone(), "A line of the preview"))
    };
    Question {
        kind: PREVIEW_CHANGES.id,
        origin,
        title: "Preview Changes".into(),
        text: "Rustide is about to change the solution as listed here.".into(),
        items: parts.into_iter().flat_map(items_of).collect(),
        note: None,
        labels: vec![(APPLY.id, "Apply".into()), (CANCEL.id, "Cancel".into())],
    }
}

/// Returns the lines about the project of `plan`, below its large name: `effects`, and what `notes` say.
fn project_items(plan: &PlannedChange, effects: &[PackageEffect], notes: &[PackageFileNote]) -> Vec<QuestionItem> {
    let mut items = vec![QuestionItem::new(plan.project_name.clone()).large()];
    items.extend(effect_items(effects));
    items.extend(note_items(plan, notes));
    if effects.is_empty() && notes.is_empty() {
        items.push(QuestionItem::new("Every package keeps its version."));
    }
    items
}

/// Returns whether the preview is switched off, which is what its check box says.
fn is_switched_off(app: &App) -> bool {
    !SettingsRegistry::get(app, &SHOW_PREVIEW)
}

/// Returns the lines about the packages that get another version, come and go, each kind below its heading and in the order of their names.
fn effect_items(effects: &[PackageEffect]) -> Vec<QuestionItem> {
    let mut sorted: Vec<&PackageEffect> = effects.iter().collect();
    sorted.sort_by_cached_key(|effect| effect.name.to_lowercase());
    let (mut updates, mut installing, mut uninstalling) = (Vec::new(), Vec::new(), Vec::new());
    for effect in sorted {
        let name = &effect.name;
        match (&effect.version_before, &effect.version_after) {
            (Some(before), Some(after)) => updates.push(format!("{name}.{before} -> {name}.{after}")),
            (None, Some(after)) => installing.push(format!("{name}.{after}")),
            (Some(before), None) => uninstalling.push(format!("{name}.{before}")),
            (None, None) => {}
        }
    }
    [("Updates:", updates), ("Installing:", installing), ("Uninstalling:", uninstalling)]
        .into_iter()
        .flat_map(|(heading, lines)| part(heading, lines))
        .collect()
}

/// Returns the lines about what `notes` say: what changes in the central file with every project that it reaches, what stays there, and which ranges go.
fn note_items(plan: &PlannedChange, notes: &[PackageFileNote]) -> Vec<QuestionItem> {
    let central = plan.central.as_ref();
    let file = central.map(|versions| file_name(&versions.file)).unwrap_or_default();
    let (mut items, mut kept, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
    for note in notes {
        match note {
            PackageFileNote::CentralVersionChanged { package, former, version } => {
                let change = former.as_ref().map_or_else(|| format!("{package}.{version}"), |former| format!("{package}.{former} -> {package}.{version}"));
                let others = central.into_iter().flat_map(|versions| versions.reached_by(package)).filter(|path| *path != plan.project).map(project_name);
                let mut projects: Vec<String> = [plan.project_name.clone()].into_iter().chain(others).collect();
                projects.sort_by_cached_key(|name| name.to_lowercase());
                items.extend(part(&format!("{change} in {file}, for these projects:"), projects));
            }
            PackageFileNote::CentralVersionKept { package, version, chosen } => {
                kept.push(if version == chosen { format!("{package}.{version}") } else { format!("{package}.{version}, not the chosen {chosen}") });
            }
            PackageFileNote::RangeReplaced { package, range, version } => ranges.push(format!("{package}: {range} -> {version}")),
        }
    }
    items.extend(part(&format!("Versions that stay as they are in {file}:"), kept));
    items.extend(part("Version ranges replaced by one version:", ranges));
    items
}

/// Returns `lines` below `heading`, or nothing without lines.
fn part(heading: &str, lines: Vec<String>) -> Vec<QuestionItem> {
    let title = (!lines.is_empty()).then(|| QuestionItem::new(heading.to_owned()).bold());
    title.into_iter().chain(lines.into_iter().map(QuestionItem::new)).collect()
}

/// Returns the name of the project at `path`.
fn project_name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/preview_question.rs"]
mod tests;
