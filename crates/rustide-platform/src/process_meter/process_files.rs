//! The [`ProcessStat`] type and the other readers of what Linux tells in the files of `/proc` and `/sys`.

use std::time::Duration;

/// The place of the state among the fields behind the name of the program in `/proc/<number>/stat`. The manual counts it as field 3.
const STATE_PLACE: usize = 0;

/// The place of the number of the process that has started this one, field 4 of the manual.
const PARENT_PLACE: usize = 1;

/// The place of the time in the program's own code, field 14 of the manual. The time in the system's code follows it.
const USER_TIME_PLACE: usize = 11;

/// The place of the time in the system's code, field 15 of the manual.
const SYSTEM_TIME_PLACE: usize = 12;

/// The place of the moment at which the process started, field 22 of the manual.
const START_PLACE: usize = 19;

/// What Rustide reads from the file `/proc/<number>/stat`. Times are in ticks of the system's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProcessStat {
    /// Whether the process has ended and is only kept until its parent asks how.
    pub(crate) has_ended: bool,
    /// The number of the process that has started this one, or of the one that has taken it over since.
    pub(crate) parent: u32,
    /// How long the threads of the process have run on processors.
    pub(crate) processor_ticks: u64,
    /// When the process started, counted from the start of the system. It tells two processes with the same number apart.
    pub(crate) start_ticks: u64,
}

/// Reads the contents of `/proc/<number>/stat`, or returns `None` when they are not what the manual describes.
pub(crate) fn parse_stat(contents: &[u8]) -> Option<ProcessStat> {
    // The name of the program can hold spaces and parentheses, so the fields are counted from behind the last one.
    let name_end = contents.iter().rposition(|byte| *byte == b')')?;
    let fields: Vec<&str> = str::from_utf8(contents.get(name_end.saturating_add(1)..)?).ok()?.split_ascii_whitespace().collect();
    let number = |place: usize| fields.get(place)?.parse::<u64>().ok();
    Some(ProcessStat {
        has_ended: matches!(*fields.get(STATE_PLACE)?, "Z" | "X" | "x"),
        parent: u32::try_from(number(PARENT_PLACE)?).ok()?,
        processor_ticks: number(USER_TIME_PLACE)?.checked_add(number(SYSTEM_TIME_PLACE)?)?,
        start_ticks: number(START_PLACE)?,
    })
}

/// Returns the anonymous memory in bytes, resident and swapped out, that `/proc/<number>/status` with these `contents` tells, or `None` when it tells none.
pub(crate) fn parse_private_bytes(contents: &[u8]) -> Option<u64> {
    // The name of the program is in this file too and need not be UTF-8.
    let text = String::from_utf8_lossy(contents);
    // A system without swap space may leave its line out.
    kibibytes(&text, "RssAnon")?.checked_add(kibibytes(&text, "VmSwap").unwrap_or(0))?.checked_mul(1_024)
}

/// Returns how many bytes of memory programs can still take, as `/proc/meminfo` with these `contents` tells it, or `None` when it does not.
pub(crate) fn parse_available_memory(contents: &[u8]) -> Option<u64> {
    kibibytes(&String::from_utf8_lossy(contents), "MemAvailable")?.checked_mul(1_024)
}

/// Returns the number in the line of `text` that begins with `name` and a colon.
fn kibibytes(text: &str, name: &str) -> Option<u64> {
    let value = text.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
    value.split_ascii_whitespace().next()?.parse().ok()
}

/// Returns when the system started, counted from 1970, as `/proc/stat` with these `contents` tells it, or `None` when it does not.
pub(crate) fn parse_boot_time(contents: &[u8]) -> Option<Duration> {
    let text = str::from_utf8(contents).ok()?;
    text.lines().find_map(|line| line.strip_prefix("btime ")?.trim().parse().ok()).map(Duration::from_secs)
}

/// Returns how many processors the list `names` of the system has, such as 7 for "0-3,8,10-11", or `None` when it is no such list.
pub(crate) fn parse_processor_list(names: &str) -> Option<u32> {
    names.trim().split(',').try_fold(0_u32, |count, range| {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        let length = last.parse::<u32>().ok()?.checked_sub(first.parse().ok()?)?.checked_add(1)?;
        count.checked_add(length)
    })
}

#[cfg(test)]
#[path = "../../tests/unit/process_meter/process_files.rs"]
mod tests;
