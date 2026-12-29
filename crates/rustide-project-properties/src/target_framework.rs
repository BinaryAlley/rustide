//! The [`TargetFramework`] type.

use crate::property_row::FrameworkPart;

/// The value of `TargetFramework`, taken apart, such as `net9.0-windows10.0.19041.0` (PROJPROP-041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetFramework {
    /// The version of .NET, as in `net9.0`.
    version: String,
    /// The operating system, as in `windows`; empty for none.
    system: String,
    /// The version of the operating system; empty when none is named.
    system_version: String,
}

impl TargetFramework {
    /// Takes `value` apart. Any text can be: what is behind the first hyphen is the system, whose version begins with the first digit.
    pub(crate) fn parse(value: &str) -> Self {
        let (version, platform) = value.trim().split_once('-').unwrap_or_else(|| (value.trim(), ""));
        let (system, system_version) = platform.split_at(platform.find(|letter: char| letter.is_ascii_digit()).unwrap_or(platform.len()));
        Self { version: version.to_owned(), system: system.to_owned(), system_version: system_version.to_owned() }
    }

    /// Returns `part` of it.
    pub(crate) fn part(&self, part: FrameworkPart) -> &str {
        match part {
            FrameworkPart::Version => &self.version,
            FrameworkPart::System => &self.system,
            FrameworkPart::SystemVersion => &self.system_version,
        }
    }

    /// Returns it with `part` set to `value`. Another system has none of the versions of the one before.
    pub(crate) fn with_part(mut self, part: FrameworkPart, value: &str) -> Self {
        match part {
            FrameworkPart::Version => value.clone_into(&mut self.version),
            FrameworkPart::System => {
                if !self.system.eq_ignore_ascii_case(value) {
                    self.system_version.clear();
                }
                value.clone_into(&mut self.system);
            }
            FrameworkPart::SystemVersion => value.clone_into(&mut self.system_version),
        }
        self
    }

    /// Returns whether this version of .NET knows systems: .NET 5.0 is the first one.
    pub(crate) fn knows_systems(&self) -> bool {
        self.version_number().is_some_and(|(major, _)| major >= 5) && !self.version.starts_with("netcoreapp")
    }

    /// Returns the value as the project file has it. A version of .NET that knows no systems is written without one.
    pub(crate) fn value(&self) -> String {
        if self.system.is_empty() || !self.knows_systems() {
            return self.version.clone();
        }
        format!("{}-{}{}", self.version, self.system, self.system_version)
    }

    /// Returns whether it is of a later version of .NET than `latest`, the last one that the installed SDK can build for, as in `9.0`.
    pub(crate) fn is_later_than(&self, latest: &str) -> bool {
        self.version_number().zip(number_of(latest)).is_some_and(|(own, known)| own > known)
    }

    /// Returns the version of .NET as numbers, unless it is of another family, such as `netstandard2.0` or `net48`.
    fn version_number(&self) -> Option<(u32, u32)> {
        number_of(self.version.strip_prefix("netcoreapp").or_else(|| self.version.strip_prefix("net"))?)
    }
}

/// Returns the two numbers of `text`, as in `9.0`.
fn number_of(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.trim().split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

#[cfg(test)]
#[path = "../tests/unit/target_framework.rs"]
mod tests;
