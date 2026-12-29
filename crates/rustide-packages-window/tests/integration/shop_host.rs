//! [`ShopHost`]: what the host for packages answers in the tests.

use rustide_host_protocol::{
    CheckPackagesOutcome, CheckPackagesRequest, CheckPackagesResponse, CheckedPackage, DescribePackageOutcome, DescribePackageRequest, DescribePackageResponse,
    FoundPackage, InstalledPackage, InstalledPackageLevel, ListInstalledPackagesOutcome, ListInstalledPackagesResponse, ListPackageFilesOutcome,
    ListPackageFilesResponse, ListPackageSourcesOutcome, ListPackageSourcesResponse, ListPackageVersionsOutcome, ListPackageVersionsRequest,
    ListPackageVersionsResponse, MessageFromHost, MessageToHost, PackageCheckResult, PackageDeprecation, PackageDetails, PackageFailure, PackageFile,
    PackageIconFormat, PackageIdentity, PackageObstacle, PackageSource, PackageSourcePlace, PackageSourceTrouble, PackageVersion, PreparePackageChangeOutcome,
    PreparePackageChangeResponse, ReadPackageIconOutcome, ReadPackageIconResponse, ReadPackageTextOutcome, ReadPackageTextResponse, SearchPackagesOutcome,
    SearchPackagesRequest, SearchPackagesResponse,
};

/// A host with the sources River and Lake, and Pond, which is switched off. The project has the top-level packages Alpha 1.0.0 and Sdk.Tools 5.0.0, which the
/// SDK brings, and with them the transitive Gamma 3.0.0. River knows Alpha 1.2.0 and Lake Alpha 2.0.0-beta.1; Gamma is deprecated.
#[derive(Debug, Clone, Default)]
#[expect(clippy::struct_excessive_bools, reason = "each is one way in which the host of a test differs, and tests combine them freely")]
pub(crate) struct ShopHost {
    /// A source that cannot be reached.
    pub(crate) unreachable_source: Option<&'static str>,
    /// Whether the project was never restored.
    pub(crate) is_not_restored: bool,
    /// Whether there is no .NET SDK.
    pub(crate) has_no_sdk: bool,
    /// Whether searches get no answer.
    pub(crate) is_silent_about_searches: bool,
    /// Whether a change that is to be tried out gets no answer.
    pub(crate) is_silent_about_changes: bool,
    /// What comes of trying a change out. Without it every change fits.
    pub(crate) change: Option<PreparePackageChangeOutcome>,
    /// The version of Alpha that the projects with these names have, or `None` for one without it. The others have 1.0.0.
    pub(crate) alpha_versions: Vec<(&'static str, Option<&'static str>)>,
    /// The NuGet configuration files that count, the most important one first.
    pub(crate) files: Vec<PackageFile>,
    /// Top-level packages that single projects have beside the others: the name of the project, the name of the package and its version.
    pub(crate) further_packages: Vec<(&'static str, &'static str, &'static str)>,
    /// The projects with these names whose packages cannot be read, each with the reason.
    pub(crate) unreadable_projects: Vec<(&'static str, String)>,
    /// What comes of trying a change out on the projects with these names, before [`Self::change`] counts.
    pub(crate) changes_of: Vec<(&'static str, PreparePackageChangeOutcome)>,
}

impl ShopHost {
    /// Returns the answer to `message`, or `None` when the host says nothing to it.
    #[expect(clippy::wildcard_enum_match_arm, reason = "this host stays silent about every message that the tests do not need, also about later ones")]
    pub(crate) fn answer(&self, message: &MessageToHost) -> Option<MessageFromHost> {
        Some(match message {
            MessageToHost::ListPackageSourcesRequest(request) => {
                let outcome = if self.has_no_sdk {
                    ListPackageSourcesOutcome::Failed { failure: PackageFailure::NoSdk { requested_version: None, global_json_path: None } }
                } else {
                    ListPackageSourcesOutcome::Listed { sources: [("River", true), ("Lake", true), ("Pond", false)].map(source).into() }
                };
                MessageFromHost::ListPackageSourcesResponse(ListPackageSourcesResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::ListPackageFilesRequest(request) => {
                let outcome = ListPackageFilesOutcome::Listed { files: self.files.clone() };
                MessageFromHost::ListPackageFilesResponse(ListPackageFilesResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::ListInstalledPackagesRequest(request) => {
                let outcome = if self.is_not_restored { ListInstalledPackagesOutcome::NotRestored } else { self.installed_in(&request.project_path) };
                MessageFromHost::ListInstalledPackagesResponse(ListInstalledPackagesResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::CheckPackagesRequest(request) => {
                let failure = self.failure_of(&request.source_name);
                let outcome = failure.map_or_else(|| checked(request), |failure| CheckPackagesOutcome::Failed { failure });
                MessageFromHost::CheckPackagesResponse(CheckPackagesResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::SearchPackagesRequest(request) if !self.is_silent_about_searches => {
                let failure = self.failure_of(&request.source_name);
                let outcome = failure.map_or_else(|| found(request), |failure| SearchPackagesOutcome::Failed { failure });
                MessageFromHost::SearchPackagesResponse(SearchPackagesResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::ListPackageVersionsRequest(request) => {
                MessageFromHost::ListPackageVersionsResponse(ListPackageVersionsResponse { request_id: request.request_id, outcome: versions(request) })
            }
            MessageToHost::DescribePackageRequest(request) => {
                MessageFromHost::DescribePackageResponse(DescribePackageResponse { request_id: request.request_id, outcome: described(request) })
            }
            MessageToHost::ReadPackageTextRequest(request) => {
                let place = request.source_name.as_deref().unwrap_or("this computer");
                let outcome = ReadPackageTextOutcome::Read { text: format!("# {}\nfrom {place}", request.package.name), is_cut: false };
                MessageFromHost::ReadPackageTextResponse(ReadPackageTextResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::ReadPackageIconRequest(request) => {
                let outcome = ReadPackageIconOutcome::Read { format: PackageIconFormat::Png, content: "iVBORw0KGgo=".to_owned() };
                MessageFromHost::ReadPackageIconResponse(ReadPackageIconResponse { request_id: request.request_id, outcome })
            }
            MessageToHost::PreparePackageChangeRequest(request) if !self.is_silent_about_changes => {
                let fits = PreparePackageChangeOutcome::Prepared { effects: Vec::new(), licenses: Vec::new(), still_needed: Vec::new() };
                let own = self.changes_of.iter().find(|(name, _)| is_project(&request.project_path, name)).map(|(_, outcome)| outcome.clone());
                let outcome = own.or_else(|| self.change.clone()).unwrap_or(fits);
                MessageFromHost::PreparePackageChangeResponse(PreparePackageChangeResponse { request_id: request.request_id, outcome })
            }
            _ => return None,
        })
    }

    /// Returns the version of Alpha that the project at `path` has.
    fn alpha_version_of(&self, path: &str) -> Option<&'static str> {
        let named = self.alpha_versions.iter().find(|(name, _)| is_project(path, name));
        named.map_or(Some("1.0.0"), |(_, version)| *version)
    }

    /// Returns the packages of the project at `path`.
    fn installed_in(&self, path: &str) -> ListInstalledPackagesOutcome {
        if let Some((_, reason)) = self.unreadable_projects.iter().find(|(name, _)| is_project(path, name)) {
            return ListInstalledPackagesOutcome::Failed { failure: PackageFailure::Failed { message: reason.clone() } };
        }
        let further = self.further_packages.iter().filter(|(name, _, _)| is_project(path, name)).map(|(_, package, version)| (*package, *version));
        installed(self.alpha_version_of(path), further)
    }

    /// Returns why the source `name` cannot be asked, if it is the one that cannot be reached.
    fn failure_of(&self, name: &str) -> Option<PackageFailure> {
        let is_reachable = self.unreachable_source != Some(name);
        (!is_reachable).then(|| PackageFailure::Source { trouble: PackageSourceTrouble::Unreachable, message: format!("{name} is dry.") })
    }
}

/// Returns whether `path` is the file of the project `name`.
fn is_project(path: &str, name: &str) -> bool {
    path.ends_with(&format!("{name}.csproj"))
}

/// Returns the source `name`.
fn source((name, is_enabled): (&str, bool)) -> PackageSource {
    PackageSource { name: name.to_owned(), place: PackageSourcePlace::Server { address: format!("https://{}.example", name.to_lowercase()) }, is_enabled }
}

/// Returns the packages of a project that has Alpha in the version `alpha`, or not at all, and the top-level packages `further` with their versions.
fn installed<'package>(alpha: Option<&str>, further: impl Iterator<Item = (&'package str, &'package str)>) -> ListInstalledPackagesOutcome {
    let package = |name: &str, version: &str, level| InstalledPackage {
        name: name.to_owned(),
        version: Some(version.to_owned()),
        level,
        frameworks: vec!["net11.0".to_owned()],
        description: Some(format!("What {name} does")),
        authors: Some("Shop".to_owned()),
    };
    let top_level = |obstacle| InstalledPackageLevel::TopLevel { version_range: None, obstacle };
    let mut packages = vec![package("Gamma", "3.0.0", InstalledPackageLevel::Transitive)];
    packages.extend(alpha.map(|version| package("Alpha", version, top_level(None))));
    packages.push(package("Sdk.Tools", "5.0.0", top_level(Some(PackageObstacle::FromSdk))));
    packages.extend(further.map(|(name, version)| package(name, version, top_level(None))));
    ListInstalledPackagesOutcome::Listed { frameworks: vec!["net11.0".to_owned()], packages, left_out_count: 0 }
}

/// Returns what is new about the packages of `request`.
fn checked(request: &CheckPackagesRequest) -> CheckPackagesOutcome {
    let is_river = request.source_name == "River";
    let known = |package: &PackageIdentity| {
        let (stable, latest) = match (package.name.as_str(), is_river) {
            ("Alpha", true) => ("1.2.0", "1.2.0"),
            ("Alpha", false) => ("1.1.0", "2.0.0-beta.1"),
            ("Sdk.Tools", _) => ("9.0.0", "9.0.0"),
            ("Gamma", true) => ("3.0.0", "3.0.0"),
            _ => return PackageCheckResult::Unknown,
        };
        let deprecation =
            (package.name == "Gamma").then(|| PackageDeprecation { reasons: Vec::new(), message: Some("Use Delta".to_owned()), alternative: None });
        PackageCheckResult::Known {
            latest_stable_version: Some(stable.to_owned()),
            latest_version: Some(latest.to_owned()),
            deprecation,
            vulnerabilities: Vec::new(),
        }
    };
    let packages = request.packages.iter().map(|package| CheckedPackage { package: package.clone(), result: known(package) }).collect();
    CheckPackagesOutcome::Checked { packages }
}

/// Returns what a source finds: each has a package of its own named after the text, and both have Common, Lake in a higher version. River has a second part.
fn found(request: &SearchPackagesRequest) -> SearchPackagesOutcome {
    let is_river = request.source_name == "River";
    let package = |name: String, version: &str| FoundPackage {
        name,
        version: version.to_owned(),
        description: None,
        authors: None,
        owners: Vec::new(),
        download_count: is_river.then_some(187),
        is_name_reserved: is_river,
    };
    if request.skipped_count > 0 {
        return SearchPackagesOutcome::Found { packages: vec![package("River.Second".to_owned(), "1.0.0")], may_have_more: false };
    }
    let own = package(format!("{}.{}", request.source_name, request.text), "1.0.0");
    let common = package("Common".to_owned(), if is_river { "1.9.0" } else { "1.10.0" });
    SearchPackagesOutcome::Found { packages: vec![own, common], may_have_more: is_river }
}

/// Returns the versions of a package at a source. Both have 1.0.0.
fn versions(request: &ListPackageVersionsRequest) -> ListPackageVersionsOutcome {
    let listed: &[(&str, bool)] = match request.source_name.as_str() {
        "River" => &[("1.2.0", false), ("1.0.0", false)],
        "Lake" if request.should_include_prerelease => &[("2.0.0-beta.1", true), ("1.1.0", false), ("1.0.0", false)],
        "Lake" => &[("1.1.0", false), ("1.0.0", false)],
        _ => return ListPackageVersionsOutcome::NotFound,
    };
    let version = |(version, is_prerelease): &(&str, bool)| PackageVersion { version: (*version).to_owned(), is_prerelease: *is_prerelease };
    ListPackageVersionsOutcome::Listed { versions: listed.iter().map(version).collect(), left_out_count: 0 }
}

/// Returns the details of a package. Version 1.0.0 is on this computer, 1.1.0 only at Lake and every other one at River.
fn described(request: &DescribePackageRequest) -> DescribePackageOutcome {
    let place = match request.package.version.as_str() {
        "1.0.0" => None,
        "1.1.0" => Some("Lake"),
        _ => Some("River"),
    };
    if request.source_name.is_some() != place.is_some() || (place.is_some() && request.source_name.as_deref() != place) {
        return DescribePackageOutcome::NotFound;
    }
    let details = PackageDetails {
        package: request.package.clone(),
        description: Some(format!("All about {}", request.package.name)),
        authors: None,
        owners: Vec::new(),
        is_name_reserved: false,
        license: None,
        must_accept_license: false,
        download_count: None,
        published_date: None,
        project_address: None,
        source_page_address: None,
        report_address: None,
        deprecation: None,
        vulnerabilities: Vec::new(),
        dependency_groups: Vec::new(),
        left_out_dependency_count: 0,
    };
    DescribePackageOutcome::Described { details: Box::new(details) }
}
