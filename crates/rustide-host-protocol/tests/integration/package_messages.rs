//! Lines of a host for packages as the frontend reads them: how much they can hold (NUGET-065), and what is no message (NUGET-066).

use rustide_host_protocol::{
    CheckPackagesOutcome, CheckPackagesResponse, CheckedPackage, DeprecationReason, DescribePackageOutcome, DescribePackageResponse, FoundPackage,
    InstalledPackage, InstalledPackageLevel, ListInstalledPackagesOutcome, ListInstalledPackagesResponse, ListPackageSourcesOutcome,
    ListPackageSourcesResponse, ListPackageVersionsOutcome, ListPackageVersionsResponse, MessageFromHost, PackageAlternative, PackageChangeRefusal,
    PackageCheckResult, PackageDependency, PackageDependencyGroup, PackageDeprecation, PackageDetails, PackageEffect, PackageFailure, PackageIdentity,
    PackageLicense, PackageLicenseDemand, PackageMessageLimits, PackageOwner, PackageSource, PackageSourcePlace, PackageVersion, PackageVulnerability,
    PreparePackageChangeOutcome, PreparePackageChangeResponse, ProtocolError, ReadPackageTextOutcome, ReadPackageTextResponse, RequestId,
    SearchPackagesOutcome, SearchPackagesResponse, StillNeededPackage, VulnerabilitySeverity, decode_message_from_host, encode_message_line,
};

/// How much the messages can hold.
type Limits = PackageMessageLimits;

/// Makes a message in which one thing has the size that is given.
type SizedMessage = Box<dyn Fn(usize) -> MessageFromHost>;

/// Something that has a limit: its name, the limit, and how a message of a size is made.
type Limited = (&'static str, usize, SizedMessage);

/// The request that all messages answer.
const REQUEST_ID: RequestId = RequestId::new(3);

/// Returns a text of `length` characters, each of which needs four bytes: a limit counts characters, not bytes.
fn text(length: usize) -> String {
    "𝄞".repeat(length)
}

/// Returns an address of `length` characters.
fn address(length: usize) -> String {
    let server = "https://a.example/";
    format!("{server}{}", "a".repeat(length.saturating_sub(server.len())))
}

/// Returns a version of a package.
fn identity() -> PackageIdentity {
    PackageIdentity { name: "River".to_owned(), version: "1.2.0".to_owned() }
}

/// Returns the answer that lists `sources`.
fn sources(sources: Vec<PackageSource>) -> MessageFromHost {
    let outcome = ListPackageSourcesOutcome::Listed { sources };
    MessageFromHost::ListPackageSourcesResponse(ListPackageSourcesResponse { request_id: REQUEST_ID, outcome })
}

/// Returns a source in a folder.
fn source() -> PackageSource {
    PackageSource { name: "Own".to_owned(), place: PackageSourcePlace::Folder { path: "D:/Packages".to_owned() }, is_enabled: true }
}

/// Returns the answer to a search that found `packages`.
fn found(packages: Vec<FoundPackage>) -> MessageFromHost {
    let outcome = SearchPackagesOutcome::Found { packages, may_have_more: false };
    MessageFromHost::SearchPackagesResponse(SearchPackagesResponse { request_id: REQUEST_ID, outcome })
}

/// Returns a package that a search found.
fn found_package() -> FoundPackage {
    FoundPackage {
        name: "River".to_owned(),
        version: "1.2.0".to_owned(),
        description: None,
        authors: None,
        owners: Vec::new(),
        download_count: None,
        is_name_reserved: false,
    }
}

/// Returns an owner without a page.
fn owner() -> PackageOwner {
    PackageOwner { name: "river".to_owned(), address: None }
}

/// Returns the answer that lists the `packages` of a project.
fn installed(packages: Vec<InstalledPackage>) -> MessageFromHost {
    let outcome = ListInstalledPackagesOutcome::Listed { frameworks: vec!["net11.0".to_owned()], packages, left_out_count: 0 };
    MessageFromHost::ListInstalledPackagesResponse(ListInstalledPackagesResponse { request_id: REQUEST_ID, outcome })
}

/// Returns a package of a project.
fn installed_package() -> InstalledPackage {
    InstalledPackage {
        name: "River".to_owned(),
        version: Some("1.2.0".to_owned()),
        level: InstalledPackageLevel::Transitive,
        frameworks: vec!["net11.0".to_owned()],
        description: None,
        authors: None,
    }
}

/// Returns the answer that says `result` about `count` packages.
fn checked(result: &PackageCheckResult, count: usize) -> MessageFromHost {
    let outcome = CheckPackagesOutcome::Checked { packages: vec![CheckedPackage { package: identity(), result: result.clone() }; count] };
    MessageFromHost::CheckPackagesResponse(CheckPackagesResponse { request_id: REQUEST_ID, outcome })
}

/// Returns the answer that says `deprecation` and `vulnerabilities` about a package.
fn warned(deprecation: Option<PackageDeprecation>, vulnerabilities: Vec<PackageVulnerability>) -> MessageFromHost {
    checked(&PackageCheckResult::Known { latest_stable_version: None, latest_version: None, deprecation, vulnerabilities }, 1)
}

/// Returns a deprecation that says nothing.
fn deprecation() -> PackageDeprecation {
    PackageDeprecation { reasons: Vec::new(), message: None, alternative: None }
}

/// Returns the answer that lists `versions`.
fn versions(versions: Vec<PackageVersion>) -> MessageFromHost {
    let outcome = ListPackageVersionsOutcome::Listed { versions, left_out_count: 0 };
    MessageFromHost::ListPackageVersionsResponse(ListPackageVersionsResponse { request_id: REQUEST_ID, outcome })
}

/// Returns the answer that describes a package with `details`.
fn described(details: PackageDetails) -> MessageFromHost {
    let outcome = DescribePackageOutcome::Described { details: Box::new(details) };
    MessageFromHost::DescribePackageResponse(DescribePackageResponse { request_id: REQUEST_ID, outcome })
}

/// Returns details that say nothing.
fn details() -> PackageDetails {
    PackageDetails {
        package: identity(),
        description: None,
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
    }
}

/// Returns a group with `count` dependencies.
fn group(count: usize) -> PackageDependencyGroup {
    let dependency = PackageDependency { name: "Water".to_owned(), version_range: None };
    PackageDependencyGroup { framework: None, dependencies: vec![dependency; count] }
}

/// Returns the answer to a change that ended with `outcome`.
fn changed(outcome: PreparePackageChangeOutcome) -> MessageFromHost {
    MessageFromHost::PreparePackageChangeResponse(PreparePackageChangeResponse { request_id: REQUEST_ID, outcome })
}

/// Returns the answer to a change that has `effects`, `licenses` to accept and packages that are `still_needed`.
fn prepared(effects: Vec<PackageEffect>, licenses: Vec<PackageLicenseDemand>, still_needed: Vec<StillNeededPackage>) -> MessageFromHost {
    changed(PreparePackageChangeOutcome::Prepared { effects, licenses, still_needed })
}

/// Returns the effect of a package that comes new.
fn effect() -> PackageEffect {
    PackageEffect { name: "River".to_owned(), version_before: None, version_after: Some("1.2.0".to_owned()), frameworks: vec!["net11.0".to_owned()] }
}

/// Returns a package whose license has to be accepted.
fn demand() -> PackageLicenseDemand {
    PackageLicenseDemand { package: identity(), authors: None, license: None }
}

/// Returns a package that another one needs.
fn still_needed() -> StillNeededPackage {
    StillNeededPackage { name: "Pond".to_owned(), needed_by: vec!["Lake".to_owned()] }
}

/// Returns what has a limit in the lists of sources, results, installed packages and versions.
fn list_limits() -> Vec<Limited> {
    vec![
        ("sources", Limits::SOURCE_COUNT, Box::new(|size| sources(vec![source(); size]))),
        ("a source", Limits::NAME_LENGTH, Box::new(|size| sources(vec![PackageSource { name: text(size), ..source() }]))),
        (
            "the folder of a source",
            Limits::PATH_LENGTH,
            Box::new(|size| sources(vec![PackageSource { place: PackageSourcePlace::Folder { path: text(size) }, ..source() }])),
        ),
        ("results", Limits::RESULT_COUNT, Box::new(|size| found(vec![found_package(); size]))),
        ("the name of a result", Limits::NAME_LENGTH, Box::new(|size| found(vec![FoundPackage { name: text(size), ..found_package() }]))),
        ("the version of a result", Limits::NAME_LENGTH, Box::new(|size| found(vec![FoundPackage { version: text(size), ..found_package() }]))),
        (
            "the description of a result",
            Limits::SUMMARY_LENGTH,
            Box::new(|size| found(vec![FoundPackage { description: Some(text(size)), ..found_package() }])),
        ),
        ("the authors of a result", Limits::SUMMARY_LENGTH, Box::new(|size| found(vec![FoundPackage { authors: Some(text(size)), ..found_package() }]))),
        ("owners", Limits::OWNER_COUNT, Box::new(|size| found(vec![FoundPackage { owners: vec![owner(); size], ..found_package() }]))),
        (
            "an owner",
            Limits::NAME_LENGTH,
            Box::new(|size| found(vec![FoundPackage { owners: vec![PackageOwner { name: text(size), ..owner() }], ..found_package() }])),
        ),
        ("installed packages", Limits::INSTALLED_COUNT, Box::new(|size| installed(vec![installed_package(); size]))),
        ("an installed version", Limits::NAME_LENGTH, Box::new(|size| installed(vec![InstalledPackage { version: Some(text(size)), ..installed_package() }]))),
        (
            "a range of versions",
            Limits::NAME_LENGTH,
            Box::new(|size| {
                let level = InstalledPackageLevel::TopLevel { version_range: Some(text(size)), obstacle: None };
                installed(vec![InstalledPackage { level, ..installed_package() }])
            }),
        ),
        (
            "the frameworks of a package",
            Limits::FRAMEWORK_COUNT,
            Box::new(|size| installed(vec![InstalledPackage { frameworks: vec!["net11.0".to_owned(); size], ..installed_package() }])),
        ),
        ("versions", Limits::VERSION_COUNT, Box::new(|size| versions(vec![PackageVersion { version: "1.0.0".to_owned(), is_prerelease: false }; size]))),
        ("a version", Limits::NAME_LENGTH, Box::new(|size| versions(vec![PackageVersion { version: text(size), is_prerelease: false }]))),
    ]
}

/// Returns what has a limit in what is known about one package.
fn detail_limits() -> Vec<Limited> {
    let vulnerability = PackageVulnerability { severity: VulnerabilitySeverity::Low, address: None };
    vec![
        ("checked packages", Limits::CHECKED_COUNT, Box::new(|size| checked(&PackageCheckResult::Unknown, size))),
        ("vulnerabilities", Limits::WARNING_COUNT, Box::new(move |size| warned(None, vec![vulnerability.clone(); size]))),
        (
            "the reasons of a deprecation",
            Limits::WARNING_COUNT,
            Box::new(|size| warned(Some(PackageDeprecation { reasons: vec![DeprecationReason::Other; size], ..deprecation() }), Vec::new())),
        ),
        (
            "the message of a deprecation",
            Limits::DESCRIPTION_LENGTH,
            Box::new(|size| warned(Some(PackageDeprecation { message: Some(text(size)), ..deprecation() }), Vec::new())),
        ),
        (
            "an alternative",
            Limits::NAME_LENGTH,
            Box::new(|size| {
                let alternative = PackageAlternative { name: text(size), version_range: None };
                warned(Some(PackageDeprecation { alternative: Some(alternative), ..deprecation() }), Vec::new())
            }),
        ),
        ("the description", Limits::DESCRIPTION_LENGTH, Box::new(|size| described(PackageDetails { description: Some(text(size)), ..details() }))),
        ("a date", Limits::NAME_LENGTH, Box::new(|size| described(PackageDetails { published_date: Some(text(size)), ..details() }))),
        ("an address", Limits::ADDRESS_LENGTH, Box::new(|size| described(PackageDetails { project_address: Some(address(size)), ..details() }))),
        (
            "the expression of a license",
            Limits::ADDRESS_LENGTH,
            Box::new(|size| {
                let license = PackageLicense::Expression { expression: text(size), address: None };
                described(PackageDetails { license: Some(license), ..details() })
            }),
        ),
        (
            "groups of dependencies",
            Limits::FRAMEWORK_COUNT,
            Box::new(|size| described(PackageDetails { dependency_groups: vec![group(0); size], ..details() })),
        ),
        (
            "dependencies in all groups",
            Limits::DEPENDENCY_COUNT,
            Box::new(|size| described(PackageDetails { dependency_groups: vec![group(1), group(size.saturating_sub(1))], ..details() })),
        ),
        (
            "a README",
            Limits::PACKAGE_TEXT_LENGTH,
            Box::new(|size| {
                let outcome = ReadPackageTextOutcome::Read { text: text(size), is_cut: true };
                MessageFromHost::ReadPackageTextResponse(ReadPackageTextResponse { request_id: REQUEST_ID, outcome })
            }),
        ),
    ]
}

/// Returns what has a limit in the answer to a change.
fn change_limits() -> Vec<Limited> {
    vec![
        ("effects", Limits::INSTALLED_COUNT, Box::new(|size| prepared(vec![effect(); size], Vec::new(), Vec::new()))),
        ("licenses", Limits::INSTALLED_COUNT, Box::new(|size| prepared(Vec::new(), vec![demand(); size], Vec::new()))),
        ("packages that are still needed", Limits::CHANGE_COUNT, Box::new(|size| prepared(Vec::new(), Vec::new(), vec![still_needed(); size]))),
        (
            "packages that need one",
            Limits::OWNER_COUNT,
            Box::new(|size| prepared(Vec::new(), Vec::new(), vec![StillNeededPackage { needed_by: vec!["Lake".to_owned(); size], ..still_needed() }])),
        ),
        (
            "the package of a refusal",
            Limits::NAME_LENGTH,
            Box::new(|size| changed(PreparePackageChangeOutcome::Refused { reason: PackageChangeRefusal::NotInstalled { package_name: text(size) } })),
        ),
        (
            "the message of a failure",
            Limits::DESCRIPTION_LENGTH,
            Box::new(|size| changed(PreparePackageChangeOutcome::Failed { failure: PackageFailure::Failed { message: text(size) } })),
        ),
        (
            "the path of a global.json",
            Limits::PATH_LENGTH,
            Box::new(|size| changed(PreparePackageChangeOutcome::Failed { failure: PackageFailure::SdkBroughtAlong { global_json_path: text(size) } })),
        ),
    ]
}

/// Covers NUGET-065: what is at its limit is a message, and what is one past it is none.
#[test]
fn decode_message_from_host_when_something_is_past_its_limit_should_fail() {
    for (case, limit, message) in list_limits().into_iter().chain(detail_limits()).chain(change_limits()) {
        // Arrange
        let largest = message(limit);
        let lines = [&largest, &message(limit + 1)].map(|message| encode_message_line(message).expect("a message always encodes"));

        // Act
        let [at_the_limit, past_it] = lines.map(|line| decode_message_from_host(&line));

        // Assert
        assert!(at_the_limit == Ok(largest), "case: {case}, the largest is refused");
        assert!(matches!(past_it, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, one more is taken");
    }
}

/// Covers NUGET-063 and NUGET-066: an answer that lacks what there must be is no message.
#[test]
fn decode_message_from_host_when_something_that_must_be_there_is_empty_should_fail() {
    // Arrange
    let cases = [
        ("a source without a name", sources(vec![PackageSource { name: String::new(), ..source() }])),
        ("a result without a name", found(vec![FoundPackage { name: String::new(), ..found_package() }])),
        ("a result without a version", found(vec![FoundPackage { version: String::new(), ..found_package() }])),
        ("an installed package that no framework has", installed(vec![InstalledPackage { frameworks: Vec::new(), ..installed_package() }])),
        ("an effect without a version", prepared(vec![PackageEffect { version_after: None, ..effect() }], Vec::new(), Vec::new())),
        ("an effect for no framework", prepared(vec![PackageEffect { frameworks: Vec::new(), ..effect() }], Vec::new(), Vec::new())),
        ("a package that nobody needs", prepared(Vec::new(), Vec::new(), vec![StillNeededPackage { needed_by: Vec::new(), ..still_needed() }])),
    ];

    for (case, message) in cases {
        let line = encode_message_line(&message).expect("a message always encodes");

        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers NUGET-061 and NUGET-066: no address with an account comes through, wherever it stands.
#[test]
fn decode_message_from_host_when_an_address_holds_an_account_should_fail() {
    // Arrange
    let secret = || "https://ann:secret@a.example/".to_owned();
    let license = PackageLicense::Expression { expression: "MIT".to_owned(), address: Some(secret()) };
    let vulnerability = PackageVulnerability { severity: VulnerabilitySeverity::Low, address: Some(secret()) };
    let cases = [
        ("a source", sources(vec![PackageSource { place: PackageSourcePlace::Server { address: secret() }, ..source() }])),
        ("an owner", found(vec![FoundPackage { owners: vec![PackageOwner { address: Some(secret()), ..owner() }], ..found_package() }])),
        ("the project", described(PackageDetails { project_address: Some(secret()), ..details() })),
        ("the page at the source", described(PackageDetails { source_page_address: Some(secret()), ..details() })),
        ("the page for reporting", described(PackageDetails { report_address: Some(secret()), ..details() })),
        ("a license", described(PackageDetails { license: Some(PackageLicense::Address { address: secret() }), ..details() })),
        ("a license to accept", prepared(Vec::new(), vec![PackageLicenseDemand { license: Some(license), ..demand() }], Vec::new())),
        ("a vulnerability", warned(None, vec![vulnerability])),
    ];

    for (case, message) in cases {
        let line = encode_message_line(&message).expect("a message always encodes");

        // Act
        let result = decode_message_from_host(&line);

        // Assert
        let hides_it = matches!(&result, Err(ProtocolError::InvalidMessage { reason }) if !reason.contains("secret"));
        assert!(hides_it, "case: {case}, unexpected result: {result:?}");
    }
}
