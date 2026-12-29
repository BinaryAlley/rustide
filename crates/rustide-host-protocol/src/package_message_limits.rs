//! The [`PackageMessageLimits`] type.

/// How much the messages about packages can hold (NUGET-065 in specs/packages/nuget-window.md). A message past one of these limits is no message for either
/// side. Lengths are counted in characters, as [`str::chars`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageMessageLimits;

impl PackageMessageLimits {
    /// The length of an address, and of the expression of a license.
    pub const ADDRESS_LENGTH: usize = 2_048;
    /// The packages in one change.
    pub const CHANGE_COUNT: usize = 100;
    /// The packages in one check.
    pub const CHECKED_COUNT: usize = 100;
    /// The configuration files in a list.
    pub const CONFIGURATION_FILE_COUNT: usize = 256;
    /// The dependencies of a version, for all frameworks together.
    pub const DEPENDENCY_COUNT: usize = 1_000;
    /// The length of the description in the details, of a deprecation's or a failure's message, and of a line of output.
    pub const DESCRIPTION_LENGTH: usize = 4_096;
    /// The frameworks of a project, a package or an effect.
    pub const FRAMEWORK_COUNT: usize = 100;
    /// The size of a picture in bytes, before it is written in Base64.
    pub const ICON_BYTES: usize = 1_048_576;
    /// The packages of a project, and those that a change affects.
    pub const INSTALLED_COUNT: usize = 10_000;
    /// The length of the name of a package, a source, an owner or a framework, of a version or a range, and of a date.
    pub const NAME_LENGTH: usize = 256;
    /// The owners of a package, and those that need one.
    pub const OWNER_COUNT: usize = 32;
    /// The other projects whose versions are in the same central file.
    pub const CENTRAL_PROJECT_COUNT: usize = 10_000;
    /// The length of a README or a license.
    pub const PACKAGE_TEXT_LENGTH: usize = 262_144;
    /// The length of a path.
    pub const PATH_LENGTH: usize = 32_767;
    /// The results in one part.
    pub const RESULT_COUNT: usize = 100;
    /// The length of the text of a search.
    pub const SEARCH_LENGTH: usize = 1_024;
    /// The results that a search can leave out.
    pub const SKIPPED_RESULT_COUNT: u32 = 10_000;
    /// The sources in a list.
    pub const SOURCE_COUNT: usize = 256;
    /// The length of the description in a row, and of the authors.
    pub const SUMMARY_LENGTH: usize = 512;
    /// The versions of a package.
    pub const VERSION_COUNT: usize = 5_000;
    /// The time for asking a source, in milliseconds.
    pub const WAIT_MILLISECONDS: u32 = 100_000;
    /// The vulnerabilities of a version, and the reasons of a deprecation.
    pub const WARNING_COUNT: usize = 32;
}
