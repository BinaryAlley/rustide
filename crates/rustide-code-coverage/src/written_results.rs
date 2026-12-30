//! Writing the results as files that other tools and people read (COVERAGE-080). This writes to the disk, so it belongs on a background thread.

use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    class_names::full_name,
    coverage_line::{CoverageLine, MemberLine, lines_of_members},
    coverage_results::{ClassCoverage, CoverageNumbers, CoverageResults, MemberCoverage},
    risk_hotspots::{HotspotLimits, HotspotRows, score_text},
};

/// What a file begins with.
const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>";

/// Writes `results`, those of a run that ended at `ended_at`, to a new file at `path` in the Cobertura format.
///
/// # Errors
///
/// Returns the error of the operating system.
pub(crate) fn write_results(path: &Path, results: &CoverageResults, ended_at: SystemTime) -> io::Result<()> {
    write_file(path, |output| write_cobertura(output, results, ended_at))
}

/// Writes the methods `hotspots` to a new file at `path`.
///
/// # Errors
///
/// Returns the error of the operating system.
pub(crate) fn write_hotspots(path: &Path, hotspots: &HotspotRows) -> io::Result<()> {
    write_file(path, |output| write_hotspot_list(output, hotspots))
}

/// Has `write` fill a file at `path`, in a folder that is created with it.
///
/// # Errors
///
/// Returns the error of the operating system.
fn write_file(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    let mut output = BufWriter::new(File::create(path)?);
    write(&mut output)?;
    output.flush()
}

/// Writes `results` to `output` in the Cobertura format: a package for each assembly, and in it a class for each source file of a class.
///
/// # Errors
///
/// Returns the error of `output`.
fn write_cobertura(output: &mut impl Write, results: &CoverageResults, ended_at: SystemTime) -> io::Result<()> {
    let numbers = results.summary();
    let seconds = ended_at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    writeln!(output, "{DECLARATION}")?;
    writeln!(
        output,
        "<coverage {} lines-covered=\"{}\" lines-valid=\"{}\" branches-covered=\"{}\" branches-valid=\"{}\" complexity=\"0\" version=\"1.9\" timestamp=\"{seconds}\">",
        rates(numbers),
        numbers.covered_lines,
        numbers.coverable_lines,
        numbers.covered_branches,
        numbers.branches,
    )?;
    writeln!(output, "  <sources />\n  <packages>")?;
    for assembly in results.assemblies() {
        let mut of_assembly = CoverageNumbers::default();
        assembly.classes.iter().for_each(|class| of_assembly.add(class.numbers));
        writeln!(output, "    <package name=\"{}\" {} complexity=\"0\">\n      <classes>", escaped(&assembly.name), rates(of_assembly))?;
        for class in &assembly.classes {
            write_class(output, class, results)?;
        }
        writeln!(output, "      </classes>\n    </package>")?;
    }
    writeln!(output, "  </packages>\n</coverage>")
}

/// Writes `class` of `results` to `output`, once for each file that it is written in.
///
/// # Errors
///
/// Returns the error of `output`.
fn write_class(output: &mut impl Write, class: &ClassCoverage, results: &CoverageResults) -> io::Result<()> {
    for file in &class.files {
        let Some(path) = results.file(*file).map(|known| known.path.to_string_lossy()) else { continue };
        let members: Vec<&MemberCoverage> = class.members.iter().filter(|member| member.file == *file).collect();
        let lines = lines_of_members(members.iter().flat_map(|member| member.lines.iter().copied()).collect());
        let mut numbers = CoverageNumbers::default();
        numbers.add_lines(&lines);
        let (name, file_name) = (full_name(&class.name), escaped(&path).into_owned());
        writeln!(output, "        <class name=\"{}\" filename=\"{file_name}\" {} complexity=\"0\">\n          <methods>", escaped(&name), rates(numbers))?;
        for member in members {
            write_method(output, member)?;
        }
        writeln!(output, "          </methods>\n          <lines>")?;
        for line in &lines {
            write_line(output, "            ", line)?;
        }
        writeln!(output, "          </lines>\n        </class>")?;
    }
    Ok(())
}

/// Writes `member` to `output`, with its lines.
///
/// # Errors
///
/// Returns the error of `output`.
fn write_method(output: &mut impl Write, member: &MemberCoverage) -> io::Result<()> {
    let written = member.name.split_once("::").map_or(member.name.as_str(), |(_, method)| method);
    let (name, signature) = written.find('(').and_then(|start| written.split_at_checked(start)).unwrap_or((written, "()"));
    let lines = member.lines.iter().map(|line: &MemberLine| lines_of_members(vec![*line])).collect::<Vec<Vec<CoverageLine>>>().concat();
    let mut numbers = CoverageNumbers::default();
    numbers.add_lines(&lines);
    let complexity = member.measures.map_or(0, |measures| measures.cyclomatic);
    writeln!(
        output,
        "            <method name=\"{}\" signature=\"{}\" {} complexity=\"{complexity}\">\n              <lines>",
        escaped(name),
        escaped(signature),
        rates(numbers)
    )?;
    for line in &lines {
        write_line(output, "                ", line)?;
    }
    writeln!(output, "              </lines>\n            </method>")
}

/// Writes `line` to `output` behind `indent`.
///
/// # Errors
///
/// Returns the error of `output`.
fn write_line(output: &mut impl Write, indent: &str, line: &CoverageLine) -> io::Result<()> {
    let CoverageLine { line: number, hits, covered_branches, branches, .. } = *line;
    if branches == 0 {
        return writeln!(output, "{indent}<line number=\"{number}\" hits=\"{hits}\" branch=\"false\" />");
    }
    let percent = u64::from(covered_branches).saturating_mul(100) / u64::from(branches).max(1);
    writeln!(output, "{indent}<line number=\"{number}\" hits=\"{hits}\" branch=\"true\" condition-coverage=\"{percent}% ({covered_branches}/{branches})\" />")
}

/// Writes `hotspots` to `output`, the worst first, with the limits that they are over.
///
/// # Errors
///
/// Returns the error of `output`.
fn write_hotspot_list(output: &mut impl Write, hotspots: &HotspotRows) -> io::Result<()> {
    let HotspotLimits { cyclomatic, crap, npath } = hotspots.limits();
    writeln!(output, "{DECLARATION}")?;
    writeln!(output, "<risk-hotspots cyclomatic-complexity-limit=\"{cyclomatic}\" crap-score-limit=\"{crap}\" npath-complexity-limit=\"{npath}\">")?;
    for hotspot in hotspots.hotspots() {
        writeln!(
            output,
            "  <method assembly=\"{}\" class=\"{}\" name=\"{}\" cyclomatic-complexity=\"{}\" crap-score=\"{}\" npath-complexity=\"{}\" />",
            escaped(&hotspot.assembly),
            escaped(&full_name(&hotspot.class)),
            escaped(&hotspot.member),
            hotspot.measures.cyclomatic,
            score_text(hotspot.crap),
            hotspot.measures.npath,
        )?;
    }
    writeln!(output, "</risk-hotspots>")
}

/// Returns the shares of `numbers` as attributes, from 0 to 1 and cut to four places. Where there is nothing to cover, the format wants 1.
fn rates(numbers: CoverageNumbers) -> String {
    let rate = |part: u64, whole: u64| {
        let parts = u128::from(part.min(whole)).saturating_mul(10_000).checked_div(u128::from(whole)).unwrap_or(10_000);
        format!("{}.{:04}", parts / 10_000, parts % 10_000)
    };
    let (lines, branches) = (rate(numbers.covered_lines, numbers.coverable_lines), rate(numbers.covered_branches, numbers.branches));
    format!("line-rate=\"{lines}\" branch-rate=\"{branches}\"")
}

/// Returns `text` as it stands in an attribute. A character that XML cannot have becomes a question mark.
fn escaped(text: &str) -> Cow<'_, str> {
    if !text.contains(|character: char| "&<>\"'".contains(character) || character.is_control() || matches!(character, '\u{FFFE}' | '\u{FFFF}')) {
        return Cow::Borrowed(text);
    }
    let mut written = String::with_capacity(text.len().saturating_add(16));
    for character in text.chars() {
        match character {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            '\'' => written.push_str("&apos;"),
            '\u{FFFE}' | '\u{FFFF}' => written.push('?'),
            other if other.is_control() => written.push('?'),
            other => written.push(other),
        }
    }
    Cow::Owned(written)
}

#[cfg(test)]
#[path = "../tests/unit/written_results.rs"]
mod tests;
