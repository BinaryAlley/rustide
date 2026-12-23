//! Reading the log of a container as the client prints it (CONTAINERS-080).

use crate::{
    clean_text::{LONG_LINE_LIMIT, clean_line},
    detail_table::DetailTable,
    listing::ROW_LIMIT,
};

/// What the last row says when the client printed more of a log than Rustide reads (CONTAINERS-111).
pub(crate) const TOO_LONG_NOTICE: &str = "The log is longer than Rustide reads.";

/// What stands below a log of which only the last lines are kept (CONTAINERS-114).
const LAST_LINES_TEXT: &str = "Rustide shows only the last 10,000 lines.";

/// How long a time is at least, as the client writes it before each line: a date, `T`, a time and a zone.
const SHORTEST_TIME: usize = 20;

/// Returns the lines of a log: those of `output`, what the container wrote to its output, and of `error_output`, what it wrote to its error output, in one
/// order by the time that the client wrote before each line, and without that time. Lines of the same time keep their order, the output first; a line
/// without a time stays behind the one before it. When `was_cut` says that the client printed more than was read, the last row says so, and the line of
/// each output at which reading stopped is left out: half a time is no time, and half a line no line (CONTAINERS-111).
pub(crate) fn read_log(output: &[u8], error_output: &[u8], was_cut: bool) -> DetailTable {
    let (output, error_output) = (String::from_utf8_lossy(output), String::from_utf8_lossy(error_output));
    let mut lines = timed_lines(whole_lines(&output, was_cut));
    lines.extend(timed_lines(whole_lines(&error_output, was_cut)));
    // The sort is stable, so lines of the same time stay as they were written.
    lines.sort_by(|left, right| left.0.cmp(right.0));
    let first = lines.len().saturating_sub(ROW_LIMIT);
    let mut rows: Vec<Vec<String>> = lines.iter().skip(first).map(|(_, text)| vec![clean_line(text, LONG_LINE_LIMIT)]).collect();
    if was_cut {
        rows.push(vec![TOO_LONG_NOTICE.to_owned()]);
    }
    DetailTable { rows, has_more: was_cut || first > 0, notice: (first > 0).then_some(LAST_LINES_TEXT) }
}

/// Returns the lines of `text` that are whole when the client `was_cut` off: without the last one when no line break ends it, because that is where
/// reading stopped. A client that was not cut off has written every line that it meant to.
fn whole_lines(text: &str, was_cut: bool) -> &str {
    if was_cut { text.rsplit_once('\n').map_or("", |(whole, _)| whole) } else { text }
}

/// Returns each line of `text` with the time before it, or with the time of the line before when it has none.
fn timed_lines(text: &str) -> Vec<(&str, &str)> {
    let mut time = "";
    text.lines()
        .map(|line| {
            let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
            if is_time(first) {
                time = first;
                (time, rest)
            } else {
                (time, line)
            }
        })
        .collect()
}

/// Returns whether `word` looks like a time as the client writes it, such as `2026-12-22T10:00:01.000000000Z`.
fn is_time(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.len() >= SHORTEST_TIME
        && bytes.first().is_some_and(u8::is_ascii_digit)
        && bytes.get(4) == Some(&b'-')
        && bytes.get(10) == Some(&b'T')
        && bytes.get(13) == Some(&b':')
}

#[cfg(test)]
#[path = "../tests/unit/container_log.rs"]
mod tests;
