//! The [`PackageQuestion`] type.

use std::num::NonZeroU32;

use rustide_host_protocol::{
    CheckPackagesRequest, DescribePackageRequest, ListInstalledPackagesRequest, ListPackageVersionsRequest, MessageToHost, PackageIdentity, PackageText,
    ReadPackageIconRequest, ReadPackageTextRequest, RequestId, SearchPackagesRequest,
};

/// The longest time that asking a source may take, in milliseconds (NUGET-048).
const SOURCE_WAIT: NonZeroU32 = NonZeroU32::MIN.saturating_add(14_999);

/// How many results a search asks for at once.
pub(crate) const PART_LENGTH: NonZeroU32 = NonZeroU32::MIN.saturating_add(49);

/// Something that a window asks the host for packages (NUGET-063). Two that are equal have the same answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackageQuestion {
    /// Which packages of the source `source` fit `text`, after the first `skipped_count`.
    Search {
        /// The name of the source.
        source: String,
        /// The text, as typed.
        text: String,
        /// Whether versions before a release count.
        should_include_prerelease: bool,
        /// How many results are known already.
        skipped_count: u32,
    },
    /// Which packages the project has, by the notes of its last restore.
    Installed {
        /// The project file.
        project_path: String,
        /// The folder with the notes.
        restore_folder: String,
    },
    /// What the source knows that is new about `packages`, at most a hundred.
    News {
        /// The name of the source.
        source: String,
        /// The packages with their installed versions.
        packages: Vec<PackageIdentity>,
    },
    /// Which versions of a package the source has.
    Versions {
        /// The name of the source.
        source: String,
        /// The name of the package.
        name: String,
        /// Whether versions before a release count.
        should_include_prerelease: bool,
    },
    /// What is known about a package.
    Details {
        /// The name of the source, or `None` to look only on this computer.
        source: Option<String>,
        /// The package.
        package: PackageIdentity,
    },
    /// A text of a package.
    Text {
        /// The name of the source, or `None` to look only on this computer.
        source: Option<String>,
        /// The package.
        package: PackageIdentity,
        /// Which text.
        text: PackageText,
    },
    /// The picture of a package.
    Picture {
        /// The name of the source, or `None` to look only on this computer.
        source: Option<String>,
        /// The package.
        package: PackageIdentity,
    },
}

impl PackageQuestion {
    /// Returns the name of the source that is asked, or `None` when nothing leaves this computer.
    pub(crate) fn source(&self) -> Option<&str> {
        match self {
            Self::Search { source, .. } | Self::News { source, .. } | Self::Versions { source, .. } => Some(source),
            Self::Details { source, .. } | Self::Text { source, .. } | Self::Picture { source, .. } => source.as_deref(),
            Self::Installed { .. } => None,
        }
    }

    /// Returns whether somebody waits for the answer in front of an empty place, unlike for marks and pictures.
    pub(crate) const fn is_urgent(&self) -> bool {
        match self {
            Self::Search { .. } | Self::Installed { .. } | Self::Versions { .. } | Self::Details { .. } | Self::Text { .. } => true,
            Self::News { .. } | Self::Picture { .. } => false,
        }
    }

    /// Returns whether an answer is kept while windows are open, until one is refreshed (NUGET-068): what a source says about single packages. What is on this
    /// computer changes by itself, and the windows hold the rest.
    pub(crate) const fn is_kept(&self) -> bool {
        match self {
            Self::Versions { .. } | Self::Details { source: Some(_), .. } | Self::Text { source: Some(_), .. } => true,
            Self::Search { .. }
            | Self::Installed { .. }
            | Self::News { .. }
            | Self::Details { source: None, .. }
            | Self::Text { source: None, .. }
            | Self::Picture { .. } => false,
        }
    }

    /// Returns the request that asks this with the configuration of the folder `folder`.
    pub(crate) fn into_message(self, request_id: RequestId, folder: String) -> MessageToHost {
        let maximum_wait_milliseconds = SOURCE_WAIT;
        match self {
            Self::Search { source: source_name, text, should_include_prerelease, skipped_count } => {
                let maximum_count = PART_LENGTH;
                MessageToHost::SearchPackagesRequest(SearchPackagesRequest {
                    request_id,
                    folder,
                    source_name,
                    text,
                    should_include_prerelease,
                    skipped_count,
                    maximum_count,
                    maximum_wait_milliseconds,
                })
            }
            Self::Installed { project_path, restore_folder } => {
                MessageToHost::ListInstalledPackagesRequest(ListInstalledPackagesRequest { request_id, folder, project_path, restore_folder })
            }
            Self::News { source: source_name, packages } => {
                MessageToHost::CheckPackagesRequest(CheckPackagesRequest { request_id, folder, source_name, packages, maximum_wait_milliseconds })
            }
            Self::Versions { source: source_name, name: package_name, should_include_prerelease } => {
                MessageToHost::ListPackageVersionsRequest(ListPackageVersionsRequest {
                    request_id,
                    folder,
                    source_name,
                    package_name,
                    should_include_prerelease,
                    maximum_wait_milliseconds,
                })
            }
            Self::Details { source: source_name, package } => {
                MessageToHost::DescribePackageRequest(DescribePackageRequest { request_id, folder, source_name, package, maximum_wait_milliseconds })
            }
            Self::Text { source: source_name, package, text } => {
                MessageToHost::ReadPackageTextRequest(ReadPackageTextRequest { request_id, folder, source_name, package, text, maximum_wait_milliseconds })
            }
            Self::Picture { source: source_name, package } => {
                MessageToHost::ReadPackageIconRequest(ReadPackageIconRequest { request_id, folder, source_name, package, maximum_wait_milliseconds })
            }
        }
    }
}
