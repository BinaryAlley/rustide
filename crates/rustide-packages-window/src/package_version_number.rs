//! The [`PackageVersionNumber`] type.

use std::cmp::Ordering;

/// The most numbers before the labels, as in `1.2.3.4`.
const MOST_NUMBERS: usize = 4;

/// The version of a package, for comparing it with others: up to four numbers, then the labels of a version before a release. What follows a `+` never counts.
/// Two versions that are written in different ways can be equal, such as `1.0` and `1.0.0`.
#[derive(Debug, Clone, Eq)]
pub(crate) struct PackageVersionNumber {
    /// The numbers; those that are not written are zero.
    numbers: [u64; MOST_NUMBERS],
    /// The labels, in lowercase. A release has none.
    labels: Vec<String>,
}

impl PackageVersionNumber {
    /// Reads `text`, or returns `None` when it is no plain version, such as a range or a floating one.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let is_plain = |part: &str| !part.is_empty() && part.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
        let (version, metadata) = text.split_once('+').map_or((text, None), |(version, metadata)| (version, Some(metadata)));
        if metadata.is_some_and(|written| !written.split('.').all(is_plain)) {
            return None;
        }
        let (release, written_labels) = version.split_once('-').map_or((version, None), |(release, labels)| (release, Some(labels)));
        let mut numbers = [0; MOST_NUMBERS];
        let mut places = numbers.iter_mut();
        for part in release.split('.') {
            let is_number = !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit());
            *places.next()? = is_number.then(|| part.parse().ok()).flatten()?;
        }
        let labels: Vec<String> = written_labels.map(|labels| labels.split('.').map(str::to_ascii_lowercase).collect()).unwrap_or_default();
        labels.iter().all(|label| is_plain(label)).then_some(Self { numbers, labels })
    }

    /// Returns whether this is a version before a release.
    pub(crate) const fn is_prerelease(&self) -> bool {
        !self.labels.is_empty()
    }
}

impl PartialEq for PackageVersionNumber {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl PartialOrd for PackageVersionNumber {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PackageVersionNumber {
    fn cmp(&self, other: &Self) -> Ordering {
        let by_labels = || match (self.is_prerelease(), other.is_prerelease()) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) | (true, true) => compare_labels(&self.labels, &other.labels),
        };
        self.numbers.cmp(&other.numbers).then_with(by_labels)
    }
}

/// Returns whether the version `text` is higher than `other`. What is no plain version is higher than nothing, and lower than every plain one.
pub(crate) fn is_higher(text: &str, other: &str) -> bool {
    PackageVersionNumber::parse(text) > PackageVersionNumber::parse(other)
}

/// Compares the labels of two versions before a release: numbers by their value and before words, words by their letters, and of two that begin the same the
/// longer one is higher.
fn compare_labels(first: &[String], second: &[String]) -> Ordering {
    let compare = |(one, other): (&String, &String)| match (one.parse::<u64>(), other.parse::<u64>()) {
        (Ok(number), Ok(other_number)) => number.cmp(&other_number),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => one.cmp(other),
    };
    let differing = first.iter().zip(second).map(compare).find(|order| order.is_ne());
    differing.unwrap_or_else(|| first.len().cmp(&second.len()))
}

#[cfg(test)]
#[path = "../tests/unit/package_version_number.rs"]
mod tests;
