//! The [`HotspotRows`] type: the methods that are complex and badly tested (COVERAGE-070 to COVERAGE-072).

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    sync::Arc,
};

use gpui::SharedString;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows, contains_ignoring_capitals};

use crate::{
    class_names::{full_name, method_name},
    coverage_columns::number_text,
    coverage_results::CoverageResults,
    coverage_rows::FileMarks,
    member_measures::MemberMeasures,
};

/// The column with the assembly.
pub(crate) const ASSEMBLY: &str = "assembly";
/// The column with the class.
pub(crate) const CLASS: &str = "class";
/// The column with the method.
pub(crate) const METHOD: &str = "method";
/// The column with the cyclomatic complexity.
const CYCLOMATIC_COMPLEXITY: &str = "cyclomatic-complexity";
/// The column with the crap score.
const CRAP_SCORE: &str = "crap-score";
/// The column with the `NPath` complexity.
const NPATH_COMPLEXITY: &str = "npath-complexity";

/// How much of each measure a method may have before it is listed (COVERAGE-071).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct HotspotLimits {
    /// The cyclomatic complexity.
    pub(crate) cyclomatic: u32,
    /// The crap score.
    pub(crate) crap: u32,
    /// The `NPath` complexity.
    pub(crate) npath: u32,
}

/// How many methods are listed at most (COVERAGE-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum HotspotCount {
    /// The ten worst.
    Ten,
    /// The hundred worst.
    #[default]
    Hundred,
    /// All of them.
    All,
}

impl HotspotCount {
    /// Every choice, in the order of the list.
    pub(crate) const ALL: [Self; 3] = [Self::Ten, Self::Hundred, Self::All];

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Ten => "10",
            Self::Hundred => "100",
            Self::All => "all",
        }
    }

    /// Returns what the list shows for it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Ten => "The 10 worst",
            Self::Hundred => "The 100 worst",
            Self::All => "All",
        }
    }

    /// Returns the choice that [`Self::name`] calls `name`, if there is one.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|count| count.name() == name)
    }

    /// Returns the greatest number of methods.
    const fn maximum(self) -> usize {
        match self {
            Self::Ten => 10,
            Self::Hundred => 100,
            Self::All => usize::MAX,
        }
    }
}

/// Everything that decides which methods are listed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct HotspotChoices {
    /// The limits.
    pub(crate) limits: HotspotLimits,
    /// The only assembly whose methods are listed, if one is chosen.
    pub(crate) assembly: Option<String>,
    /// How many are listed.
    pub(crate) count: HotspotCount,
    /// The text that the class or the method has in its name, whatever the capitals. It is as it was typed.
    pub(crate) filter: String,
}

/// A method that is over a limit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Hotspot {
    /// What tells it apart, also from those of other runs.
    pub(crate) key: u64,
    /// Its assembly.
    pub(crate) assembly: String,
    /// Its class, as the results have it.
    pub(crate) class: String,
    /// Its name as the results have it.
    pub(crate) member: String,
    /// How complex it is.
    pub(crate) measures: MemberMeasures,
    /// Its crap score.
    pub(crate) crap: f64,
    /// How many times over a limit it is, by the measure that is the most over its own.
    factor: f64,
}

/// The listed methods at one moment. Clones share them.
#[derive(Debug, Clone, Default)]
pub(crate) struct HotspotRows(Arc<MadeHotspots>);

/// The methods and what is known of them.
#[derive(Debug, Default)]
struct MadeHotspots {
    /// The methods, the worst first.
    hotspots: Vec<Hotspot>,
    /// Where each of them is.
    positions: HashMap<u64, usize>,
    /// The limits that they were chosen by.
    limits: HotspotLimits,
    /// The text that was filtered by, in small letters.
    filter: String,
    /// How many there are, listed or not.
    found_count: usize,
    /// Whether the results have measures at all.
    has_measures: bool,
}

impl HotspotRows {
    /// Returns the methods of `results` as `choices` say, without those in files that `files` closes. This goes through all members, so it belongs on a
    /// background thread.
    pub(crate) fn new(results: &CoverageResults, choices: &HotspotChoices, files: &FileMarks) -> Self {
        let mut made = MadeHotspots { limits: choices.limits, filter: choices.filter.to_lowercase(), ..MadeHotspots::default() };
        let needle = made.filter.clone();
        for assembly in results.assemblies() {
            let is_chosen = choices.assembly.as_ref().is_none_or(|name| *name == assembly.name);
            for class in assembly.classes.iter().filter(|class| files.may_tell(class)) {
                for member in &class.members {
                    let Some(measures) = member.measures else { continue };
                    made.has_measures = true;
                    let covered = member.lines.iter().filter(|line| line.hits > 0).count();
                    let crap = measures.crap_score(covered, member.lines.len());
                    let Some(factor) = choices.limits.exceeded_by(measures, crap).filter(|_| is_chosen) else { continue };
                    let is_found = |text: &str| contains_ignoring_capitals(text, &needle);
                    if !is_found(&full_name(&class.name)) && !is_found(&method_name(&member.name)) {
                        continue;
                    }
                    let (assembly, class, member) = (assembly.name.clone(), class.name.clone(), member.name.clone());
                    let key = hotspot_key(&assembly, &class, &member);
                    made.hotspots.push(Hotspot { key, assembly, class, member, measures, crap, factor });
                }
            }
        }
        // Equal ones stay in the order of their names.
        made.hotspots.sort_by(|one, other| other.factor.total_cmp(&one.factor));
        made.found_count = made.hotspots.len();
        made.hotspots.truncate(choices.count.maximum());
        made.positions = made.hotspots.iter().enumerate().map(|(position, hotspot)| (hotspot.key, position)).collect();
        Self(Arc::new(made))
    }

    /// Returns the listed methods, the worst first.
    pub(crate) fn hotspots(&self) -> &[Hotspot] {
        &self.0.hotspots
    }

    /// Returns the method with the key `key`.
    pub(crate) fn hotspot_of(&self, key: u64) -> Option<&Hotspot> {
        self.0.hotspots.get(*self.0.positions.get(&key)?)
    }

    /// Returns how many methods there are, listed or not.
    pub(crate) fn found_count(&self) -> usize {
        self.0.found_count
    }

    /// Returns whether the results have measures at all.
    pub(crate) fn has_measures(&self) -> bool {
        self.0.has_measures
    }

    /// Returns the limits that the methods were chosen by.
    pub(crate) fn limits(&self) -> HotspotLimits {
        self.0.limits
    }
}

impl ListRows for HotspotRows {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.0.hotspots.len()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        self.0.hotspots.get(position).map(|hotspot| hotspot.key)
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }
}

impl HotspotLimits {
    /// Returns how many times over its limit the worst measure is, or `None` when none is over it. A limit of nothing counts as one here.
    fn exceeded_by(self, measures: MemberMeasures, crap: f64) -> Option<f64> {
        let compared = [(f64::from(measures.cyclomatic), self.cyclomatic), (crap, self.crap), (f64::from(measures.npath), self.npath)];
        let over = compared.into_iter().map(|(value, limit)| (value, f64::from(limit))).filter(|(value, limit)| value > limit);
        over.map(|(value, limit)| value / limit.max(1.0)).max_by(f64::total_cmp)
    }
}

/// Returns the key of the method `member` of `class` in `assembly`. It is made of the names alone, so it is the same in every run.
pub(crate) fn hotspot_key(assembly: &str, class: &str, member: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (assembly, class, member).hash(&mut hasher);
    hasher.finish()
}

/// Returns `score` as the window writes it.
pub(crate) fn score_text(score: f64) -> String {
    format!("{score:.1}")
}

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn hotspot_content(metrics: &ThemeMetrics) -> ColumnListContent<HotspotRows> {
    let measure = ColumnWidth::Fixed(metrics.coverage_measure_width);
    let column = |id: &'static str, heading: &'static str, width: ColumnWidth, has_tooltip: bool| ListColumn { id, heading, width, has_tooltip };
    ColumnListContent {
        columns: vec![
            column(ASSEMBLY, "Assembly", measure, true),
            column(CLASS, "Class", ColumnWidth::Fixed(metrics.coverage_class_width), true),
            column(METHOD, "Method", ColumnWidth::Rest, true),
            column(CYCLOMATIC_COMPLEXITY, "Cyclomatic complexity", measure, false),
            column(CRAP_SCORE, "Crap score", measure, false),
            column(NPATH_COMPLEXITY, "NPath complexity", measure, false),
        ],
        cells,
        full_text,
    }
}

/// Returns the cells of the method at `position`. A value over its limit is marked by its color and in bold.
fn cells(rows: &HotspotRows, position: usize) -> Vec<ListCell> {
    let Some(hotspot) = rows.hotspots().get(position) else { return Vec::new() };
    let (limits, filter) = (rows.limits(), rows.0.filter.as_str());
    let value = |text: String, is_over: bool| {
        let cell = ListCell::text(&text).aligned_right();
        if is_over { cell.bold().with_tone(CellTone::Warning) } else { cell }
    };
    let MemberMeasures { cyclomatic, npath } = hotspot.measures;
    vec![
        ListCell::text(&hotspot.assembly),
        ListCell::text(&full_name(&hotspot.class)).with_search(filter),
        ListCell::text(&method_name(&hotspot.member)).with_search(filter),
        value(number_text(u64::from(cyclomatic)), cyclomatic > limits.cyclomatic),
        value(score_text(hotspot.crap), hotspot.crap > f64::from(limits.crap)),
        value(number_text(u64::from(npath)), npath > limits.npath),
    ]
}

/// Returns the whole text of `column` of the method at `position`, for the tooltip of one that is cut off.
fn full_text(rows: &HotspotRows, position: usize, column: &'static str) -> Option<SharedString> {
    let hotspot = rows.hotspots().get(position)?;
    match column {
        ASSEMBLY => Some(hotspot.assembly.clone().into()),
        CLASS => Some(full_name(&hotspot.class).into()),
        METHOD => Some(method_name(&hotspot.member).into()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../tests/unit/risk_hotspots.rs"]
mod tests;
