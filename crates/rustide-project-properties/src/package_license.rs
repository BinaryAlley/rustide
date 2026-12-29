//! The license of a package: [`LicenseKind`], how it is named (PROJPROP-042).

use crate::property_row::RowChoice;

/// The property with the license as an expression.
pub(crate) const LICENSE_EXPRESSION: &str = "PackageLicenseExpression";

/// The property with the file that has its text.
pub(crate) const LICENSE_FILE: &str = "PackageLicenseFile";

/// The property with the address of its text, which NuGet has given up.
pub(crate) const LICENSE_ADDRESS: &str = "PackageLicenseUrl";

/// Every property that names a license. A package can have only one of them.
pub(crate) const LICENSE_PROPERTIES: [&str; 3] = [LICENSE_EXPRESSION, LICENSE_FILE, LICENSE_ADDRESS];

/// The ways in which a package can name its license, as the list shows them.
pub(crate) const LICENSE_CHOICES: [RowChoice; 3] = [
    RowChoice { value: LicenseKind::None.value(), label: "None" },
    RowChoice { value: LicenseKind::Expression.value(), label: "A known license, by its identifier" },
    RowChoice { value: LicenseKind::File.value(), label: "A file of the project" },
];

/// How a package names its license.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LicenseKind {
    /// It does not.
    None,
    /// By an expression, such as `MIT OR Apache-2.0`.
    Expression,
    /// By a file with its text.
    File,
}

impl LicenseKind {
    /// Returns what the commands and the state call it.
    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Expression => "expression",
            Self::File => "file",
        }
    }

    /// Returns the one that is called `value`.
    pub(crate) fn of(value: &str) -> Self {
        [Self::Expression, Self::File].into_iter().find(|kind| kind.value() == value).unwrap_or(Self::None)
    }
}

/// Returns the properties that go when `name` gets a value, since a package cannot have both.
pub(crate) fn excluded_properties(name: &str) -> impl Iterator<Item = &'static str> {
    let is_license = LICENSE_PROPERTIES.contains(&name);
    let name = name.to_owned();
    LICENSE_PROPERTIES.into_iter().filter(move |other| is_license && *other != name)
}

#[cfg(test)]
#[path = "../tests/unit/package_license.rs"]
mod tests;
