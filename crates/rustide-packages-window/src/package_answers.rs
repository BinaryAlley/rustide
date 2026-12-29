//! Takes what the windows need out of the answers of the host for packages. It runs in the background, because an answer can have megabytes.

use std::collections::HashMap;

use rustide_host_protocol::{
    CheckPackagesOutcome, DescribePackageOutcome, FoundPackage, ListInstalledPackagesOutcome, ListPackageSourcesOutcome, ListPackageVersionsOutcome,
    MessageFromHost, PackageCheckResult, PackageDetails, PackageSource, PackageVersion, ReadPackageIconOutcome, ReadPackageTextOutcome, SearchPackagesOutcome,
};

use crate::{
    installed_packages::InstalledPackages, package_news::PackageNews, package_pictures::Picture, package_trouble::PackageTrouble,
    picture_content::decode_base64,
};

/// A part of the results of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundPart {
    /// The packages, in the order of the source.
    pub(crate) packages: Vec<FoundPackage>,
    /// Whether the source may have more.
    pub(crate) may_have_more: bool,
}

/// The versions of a package at a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedVersions {
    /// The versions, the newest first.
    pub(crate) versions: Vec<PackageVersion>,
    /// How many were too many to be told.
    pub(crate) left_out_count: u32,
}

/// The README or the license of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageWords {
    /// The text.
    pub(crate) text: String,
    /// Whether it was too long and lacks its end.
    pub(crate) is_cut: bool,
}

/// Returns the sources.
///
/// # Errors
///
/// Returns why they are not known. The same holds for the other functions of this file and what they return.
pub(crate) fn read_sources(message: &MessageFromHost) -> Result<Vec<PackageSource>, PackageTrouble> {
    let MessageFromHost::ListPackageSourcesResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ListPackageSourcesOutcome::Listed { sources } => Ok(sources.clone()),
        ListPackageSourcesOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ListPackageSourcesOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns a part of the results of a search.
pub(crate) fn read_found(message: &MessageFromHost) -> Result<FoundPart, PackageTrouble> {
    let MessageFromHost::SearchPackagesResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        SearchPackagesOutcome::Found { packages, may_have_more } => Ok(FoundPart { packages: packages.clone(), may_have_more: *may_have_more }),
        SearchPackagesOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        SearchPackagesOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns the installed packages, or `None` when the project was never restored.
pub(crate) fn read_installed(message: &MessageFromHost) -> Result<Option<InstalledPackages>, PackageTrouble> {
    let MessageFromHost::ListInstalledPackagesResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ListInstalledPackagesOutcome::Listed { packages, left_out_count, .. } => Ok(Some(InstalledPackages::restored(packages.clone(), *left_out_count))),
        ListInstalledPackagesOutcome::NotRestored => Ok(None),
        ListInstalledPackagesOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ListInstalledPackagesOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns what is new about the packages that were asked about, by their names in lowercase. A package that the source does not know, or could not be asked
/// about, is not among them (NUGET-051).
pub(crate) fn read_news(message: &MessageFromHost) -> Result<HashMap<String, PackageNews>, PackageTrouble> {
    let MessageFromHost::CheckPackagesResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        CheckPackagesOutcome::Checked { packages } => {
            let known = packages.iter().filter_map(|checked| match &checked.result {
                PackageCheckResult::Known { latest_stable_version, latest_version, deprecation, vulnerabilities } => {
                    let news = PackageNews {
                        latest_stable_version: latest_stable_version.clone(),
                        latest_version: latest_version.clone(),
                        deprecation: deprecation.clone(),
                        vulnerabilities: vulnerabilities.clone(),
                    };
                    Some((checked.package.name.to_lowercase(), news))
                }
                PackageCheckResult::Unknown | PackageCheckResult::Failed { .. } => None,
            });
            Ok(known.collect())
        }
        CheckPackagesOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        CheckPackagesOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns the versions of a package.
pub(crate) fn read_versions(message: &MessageFromHost) -> Result<ListedVersions, PackageTrouble> {
    let MessageFromHost::ListPackageVersionsResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ListPackageVersionsOutcome::Listed { versions, left_out_count } => Ok(ListedVersions { versions: versions.clone(), left_out_count: *left_out_count }),
        ListPackageVersionsOutcome::NotFound => Err(PackageTrouble::NotFound),
        ListPackageVersionsOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ListPackageVersionsOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns what is known about a package.
pub(crate) fn read_details(message: &MessageFromHost) -> Result<PackageDetails, PackageTrouble> {
    let MessageFromHost::DescribePackageResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        DescribePackageOutcome::Described { details } => Ok(details.as_ref().clone()),
        DescribePackageOutcome::NotFound => Err(PackageTrouble::NotFound),
        DescribePackageOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        DescribePackageOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns a text of a package, or `None` when it has none.
pub(crate) fn read_words(message: &MessageFromHost) -> Result<Option<PackageWords>, PackageTrouble> {
    let MessageFromHost::ReadPackageTextResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ReadPackageTextOutcome::Read { text, is_cut } => Ok(Some(PackageWords { text: text.clone(), is_cut: *is_cut })),
        ReadPackageTextOutcome::Missing => Ok(None),
        ReadPackageTextOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ReadPackageTextOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}

/// Returns the picture of a package, or `None` when it has none.
pub(crate) fn read_picture(message: &MessageFromHost) -> Result<Option<Picture>, PackageTrouble> {
    let MessageFromHost::ReadPackageIconResponse(response) = message else { return Err(PackageTrouble::Misunderstood) };
    match &response.outcome {
        ReadPackageIconOutcome::Read { format, content } => Ok(decode_base64(content).map(|bytes| Picture { format: *format, bytes: bytes.into() })),
        ReadPackageIconOutcome::Missing => Ok(None),
        ReadPackageIconOutcome::Cancelled => Err(PackageTrouble::Cancelled),
        ReadPackageIconOutcome::Failed { failure } => Err(PackageTrouble::Failed(failure.clone())),
    }
}
