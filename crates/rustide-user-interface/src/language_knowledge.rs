//! The [`LanguageKnowledge`] type.

use gpui::{App, Global};

/// What the language services know of the code, of which the shell tells everyone who observes this global that it has become more or something else: the one
/// way to say so, whatever the cause (SYNTAX-083). A solution that the language host has loaded is one, also when a new host had to load it again.
///
/// It says only that something has changed, not what, and it carries no answers. Whoever shows something that came from a language service asks for it again:
/// at once when it is on the screen, and otherwise when it is shown next. Until the new answer is there, the old one stays.
#[derive(Debug, Default)]
pub struct LanguageKnowledge {
    /// How often it has changed.
    change_count: u64,
    /// Whether the language services are loading a solution, or are about to.
    is_loading: bool,
    /// Why else they do not know the whole solution now, each reason once.
    gaps: Vec<SolutionGap>,
}

/// Why the language services do not know the whole solution now, though what they said about it before may still be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SolutionGap {
    /// The host has been asked to load the solution, the first time or again.
    Loading,
    /// A new host loads what the one before had.
    NewHost,
    /// The solution is loaded only once a person goes on (MCPOPTIONS-065).
    Waiting,
}

impl Global for LanguageKnowledge {}

impl LanguageKnowledge {
    /// Tells everyone who observes this global in `app` that the language services know more or something else from now on. What is asked of them after this
    /// call must be answered from the new knowledge.
    pub fn mark_changed(app: &mut App) {
        let knowledge = app.default_global::<Self>();
        knowledge.change_count = knowledge.change_count.saturating_add(1);
    }

    /// Notes whether the language services are loading a solution, or are about to once its file has been read. Until that has ended, whatever it led to, they
    /// know each document only by itself, so what they say about the whole solution is wrong. Observers are told when this changes.
    pub fn set_loading(app: &mut App, is_loading: bool) {
        if Self::is_loading(app) != is_loading {
            app.default_global::<Self>().is_loading = is_loading;
        }
    }

    /// Returns whether the language services are loading a solution, or are about to.
    pub fn is_loading(app: &App) -> bool {
        app.try_global::<Self>().is_some_and(|knowledge| knowledge.is_loading)
    }

    /// Returns whether the language services lack a part of the open solution because it is being loaded: the first time, again for another configuration or
    /// other packages, or by a new host. What must have every use of a name, such as a rename, waits for that (RENAME-004). Unlike [`Self::is_loading`] it
    /// holds too while what was shown before stays in place. Observers are told when this changes.
    pub fn lacks_solution(app: &App) -> bool {
        Self::is_loading(app) || Self::has_gap(app, SolutionGap::Loading) || Self::has_gap(app, SolutionGap::NewHost)
    }

    /// Returns whether the language services go without the solution as it is now until a person goes on (MCPOPTIONS-065).
    pub fn waits_for_person(app: &App) -> bool {
        Self::has_gap(app, SolutionGap::Waiting)
    }

    /// Returns whether the solution is not known for the reason `gap`.
    fn has_gap(app: &App, gap: SolutionGap) -> bool {
        app.try_global::<Self>().is_some_and(|knowledge| knowledge.gaps.contains(&gap))
    }

    /// Notes that the solution is not known for the reason `gap` from now on.
    pub(crate) fn note_gap(app: &mut App, gap: SolutionGap) {
        if !Self::has_gap(app, gap) {
            app.default_global::<Self>().gaps.push(gap);
        }
    }

    /// Notes that the reason `gap` holds no longer.
    pub(crate) fn forget_gap(app: &mut App, gap: SolutionGap) {
        if Self::has_gap(app, gap) {
            app.default_global::<Self>().gaps.retain(|known| *known != gap);
        }
    }

    /// Returns how often it has changed, so that whoever was hidden meanwhile sees whether its answers are from before.
    pub fn change_count(app: &App) -> u64 {
        app.try_global::<Self>().map_or(0, |knowledge| knowledge.change_count)
    }
}
