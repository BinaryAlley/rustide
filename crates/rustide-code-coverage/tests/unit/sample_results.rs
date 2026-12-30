//! Results of coverage for the unit tests, made of members with lines and measures.

use std::path::Path;

use rustide_platform::PathDestination;

use crate::{
    collected_coverage::{CollectedCoverage, CollectedMember},
    coverage_results::{CoverageResults, FileFacts},
    member_measures::MemberMeasures,
};

/// A member of a class: its assembly, its class, its source file, the hits of its lines from line 1 on, and its measures.
pub(crate) type SampleMember<'text> = ((&'text str, &'text str, &'text str), &'text [i64], Option<(u32, u32)>);

/// Returns the results of `members`, whose files all have ten lines. Each member is called `System.Void Class::Run<number>()`.
pub(crate) fn sample_results(members: &[SampleMember<'_>]) -> CoverageResults {
    let mut collected = CollectedCoverage::default();
    for (place, ((assembly, class, file), hits, measures)) in members.iter().enumerate() {
        let measures = measures.map(|(cyclomatic, npath)| MemberMeasures { cyclomatic, npath });
        let mut member = CollectedMember { measures, ..CollectedMember::default() };
        (1..).zip(*hits).for_each(|(line, count)| member.add_line(line, *count));
        let number = collected.number_of(Path::new(file)).expect("there are few files");
        collected.add(assembly, class, (number, format!("System.Void {class}::Run{place}()")), member);
    }
    let facts =
        collected.files().iter().map(|path| FileFacts { line_count: Some(10), is_changed: false, destination: PathDestination::by_name(path) }).collect();
    CoverageResults::new(collected, facts)
}
