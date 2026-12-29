//! What the messages about packages must keep to besides their types: the limits of NUGET-065, and what NUGET-066 in specs/packages/nuget-window.md says.

use crate::{
    CheckPackagesOutcome, DescribePackageOutcome, FoundPackage, InstalledPackage, InstalledPackageLevel, ListInstalledPackagesOutcome, ListPackageFilesOutcome,
    ListPackageSourcesOutcome, ListPackageVersionsOutcome, MessageFromHost, PackageChangeRefusal, PackageCheckResult, PackageDeprecation, PackageDetails,
    PackageEffect, PackageFailure, PackageIdentity, PackageLicense, PackageMessageLimits, PackageOwner, PackageSource, PackageSourcePlace,
    PackageVulnerability, PreparePackageChangeOutcome, ProtocolError, ReadPackageIconOutcome, ReadPackageTextOutcome, SearchPackagesOutcome,
    field_check::{check_count, check_length, check_not_empty, check_optional, invalid},
};

/// Checks that `message`, if it is about packages, is within every limit and has no address or picture that cannot be one. Every other message passes.
///
/// # Errors
///
/// Returns [`ProtocolError::InvalidMessage`] that names the first field that is wrong.
pub(crate) fn check_package_message(message: &MessageFromHost) -> Result<(), ProtocolError> {
    if let MessageFromHost::ListPackageSourcesResponse(response) = message {
        check_sources_outcome(&response.outcome)
    } else if let MessageFromHost::ListPackageFilesResponse(response) = message {
        check_files_outcome(&response.outcome)
    } else if let MessageFromHost::SearchPackagesResponse(response) = message {
        check_search_outcome(&response.outcome)
    } else if let MessageFromHost::ListInstalledPackagesResponse(response) = message {
        check_installed_outcome(&response.outcome)
    } else if let MessageFromHost::CheckPackagesResponse(response) = message {
        check_checked_outcome(&response.outcome)
    } else if let MessageFromHost::ListPackageVersionsResponse(response) = message {
        check_versions_outcome(&response.outcome)
    } else if let MessageFromHost::DescribePackageResponse(response) = message {
        check_description_outcome(&response.outcome)
    } else if let MessageFromHost::ReadPackageTextResponse(response) = message {
        check_text_outcome(&response.outcome)
    } else if let MessageFromHost::ReadPackageIconResponse(response) = message {
        check_icon_outcome(&response.outcome)
    } else if let MessageFromHost::PreparePackageChangeResponse(response) = message {
        check_change_outcome(&response.outcome)
    } else {
        Ok(())
    }
}

/// Checks the answer to a request to list sources.
fn check_sources_outcome(outcome: &ListPackageSourcesOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ListPackageSourcesOutcome::Listed { sources } => {
            check_count("sources", sources, PackageMessageLimits::SOURCE_COUNT)?;
            sources.iter().try_for_each(check_source)
        }
        ListPackageSourcesOutcome::Cancelled => Ok(()),
        ListPackageSourcesOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks a source, of whose address nothing may be told that could be a key (NUGET-061).
fn check_source(source: &PackageSource) -> Result<(), ProtocolError> {
    check_name("name", &source.name)?;
    match &source.place {
        PackageSourcePlace::Server { address } => {
            check_address("address", address)?;
            let has_more = address.split_once("://").is_some_and(|(_, rest)| rest.contains(['/', '?', '#', '\\']));
            if has_more { Err(invalid("the field `address` of a source holds more than a server".to_owned())) } else { Ok(()) }
        }
        PackageSourcePlace::Folder { path } => check_length("path", path, PackageMessageLimits::PATH_LENGTH),
    }
}

/// Checks the answer to a request to list configuration files.
fn check_files_outcome(outcome: &ListPackageFilesOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ListPackageFilesOutcome::Listed { files } => {
            check_count("files", files, PackageMessageLimits::CONFIGURATION_FILE_COUNT)?;
            files.iter().try_for_each(|file| {
                check_not_empty("path", file.path.is_empty())?;
                check_length("path", &file.path, PackageMessageLimits::PATH_LENGTH)
            })
        }
        ListPackageFilesOutcome::Cancelled => Ok(()),
        ListPackageFilesOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks the answer to a search.
fn check_search_outcome(outcome: &SearchPackagesOutcome) -> Result<(), ProtocolError> {
    match outcome {
        SearchPackagesOutcome::Found { packages, .. } => {
            check_count("packages", packages, PackageMessageLimits::RESULT_COUNT)?;
            packages.iter().try_for_each(check_found)
        }
        SearchPackagesOutcome::Cancelled => Ok(()),
        SearchPackagesOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks a package that was found.
fn check_found(package: &FoundPackage) -> Result<(), ProtocolError> {
    check_name("name", &package.name)?;
    check_name("version", &package.version)?;
    check_optional("description", package.description.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)?;
    check_optional("authors", package.authors.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)?;
    check_owners(&package.owners)
}

/// Checks the answer to a request to list the packages of a project.
fn check_installed_outcome(outcome: &ListInstalledPackagesOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ListInstalledPackagesOutcome::Listed { frameworks, packages, .. } => {
            check_names("frameworks", frameworks, PackageMessageLimits::FRAMEWORK_COUNT)?;
            check_count("packages", packages, PackageMessageLimits::INSTALLED_COUNT)?;
            packages.iter().try_for_each(check_installed)
        }
        ListInstalledPackagesOutcome::NotRestored | ListInstalledPackagesOutcome::Cancelled => Ok(()),
        ListInstalledPackagesOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks a package of a project.
fn check_installed(package: &InstalledPackage) -> Result<(), ProtocolError> {
    check_name("name", &package.name)?;
    check_optional_name("version", package.version.as_deref())?;
    match &package.level {
        InstalledPackageLevel::TopLevel { version_range, .. } => check_optional_name("versionRange", version_range.as_deref())?,
        InstalledPackageLevel::Transitive => {}
    }
    check_not_empty("frameworks", package.frameworks.is_empty())?;
    check_names("frameworks", &package.frameworks, PackageMessageLimits::FRAMEWORK_COUNT)?;
    check_optional("description", package.description.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)?;
    check_optional("authors", package.authors.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)
}

/// Checks the answer to a request to check packages.
fn check_checked_outcome(outcome: &CheckPackagesOutcome) -> Result<(), ProtocolError> {
    match outcome {
        CheckPackagesOutcome::Checked { packages } => {
            check_count("packages", packages, PackageMessageLimits::CHECKED_COUNT)?;
            for checked in packages {
                check_identity(&checked.package)?;
                check_result(&checked.result)?;
            }
            Ok(())
        }
        CheckPackagesOutcome::Cancelled => Ok(()),
        CheckPackagesOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks what is known about an installed package.
fn check_result(result: &PackageCheckResult) -> Result<(), ProtocolError> {
    match result {
        PackageCheckResult::Known { latest_stable_version, latest_version, deprecation, vulnerabilities } => {
            check_optional_name("latestStableVersion", latest_stable_version.as_deref())?;
            check_optional_name("latestVersion", latest_version.as_deref())?;
            check_warnings(deprecation.as_ref(), vulnerabilities)
        }
        PackageCheckResult::Unknown => Ok(()),
        PackageCheckResult::Failed { failure } => check_failure(failure),
    }
}

/// Checks the answer to a request to list versions.
fn check_versions_outcome(outcome: &ListPackageVersionsOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ListPackageVersionsOutcome::Listed { versions, .. } => {
            check_count("versions", versions, PackageMessageLimits::VERSION_COUNT)?;
            versions.iter().try_for_each(|version| check_name("version", &version.version))
        }
        ListPackageVersionsOutcome::NotFound | ListPackageVersionsOutcome::Cancelled => Ok(()),
        ListPackageVersionsOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks the answer to a request to describe a package.
fn check_description_outcome(outcome: &DescribePackageOutcome) -> Result<(), ProtocolError> {
    match outcome {
        DescribePackageOutcome::Described { details } => check_details(details),
        DescribePackageOutcome::NotFound | DescribePackageOutcome::Cancelled => Ok(()),
        DescribePackageOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks the details of a package.
fn check_details(details: &PackageDetails) -> Result<(), ProtocolError> {
    check_identity(&details.package)?;
    check_optional("description", details.description.as_deref(), PackageMessageLimits::DESCRIPTION_LENGTH)?;
    check_optional("authors", details.authors.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)?;
    check_owners(&details.owners)?;
    details.license.as_ref().map_or(Ok(()), check_license)?;
    check_optional_name("publishedDate", details.published_date.as_deref())?;
    check_optional_address("projectAddress", details.project_address.as_deref())?;
    check_optional_address("sourcePageAddress", details.source_page_address.as_deref())?;
    check_optional_address("reportAddress", details.report_address.as_deref())?;
    check_warnings(details.deprecation.as_ref(), &details.vulnerabilities)?;
    check_count("dependencyGroups", &details.dependency_groups, PackageMessageLimits::FRAMEWORK_COUNT)?;
    let mut count: usize = 0;
    for group in &details.dependency_groups {
        check_optional_name("framework", group.framework.as_deref())?;
        count = count.saturating_add(group.dependencies.len());
        if count > PackageMessageLimits::DEPENDENCY_COUNT {
            return Err(invalid(format!("the field `dependencies` holds more than {} entries in all groups", PackageMessageLimits::DEPENDENCY_COUNT)));
        }
        for dependency in &group.dependencies {
            check_name("name", &dependency.name)?;
            check_optional_name("versionRange", dependency.version_range.as_deref())?;
        }
    }
    Ok(())
}

/// Checks the answer to a request to read a text.
fn check_text_outcome(outcome: &ReadPackageTextOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ReadPackageTextOutcome::Read { text, .. } => check_length("text", text, PackageMessageLimits::PACKAGE_TEXT_LENGTH),
        ReadPackageTextOutcome::Missing | ReadPackageTextOutcome::Cancelled => Ok(()),
        ReadPackageTextOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks the answer to a request to read a picture.
fn check_icon_outcome(outcome: &ReadPackageIconOutcome) -> Result<(), ProtocolError> {
    match outcome {
        ReadPackageIconOutcome::Read { content, .. } => {
            check_not_empty("content", content.is_empty())?;
            check_base64(content)
        }
        ReadPackageIconOutcome::Missing | ReadPackageIconOutcome::Cancelled => Ok(()),
        ReadPackageIconOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks that `content` is Base64 of at most [`PackageMessageLimits::ICON_BYTES`] bytes: groups of four letters, of which the last may end with one or two
/// `=`.
fn check_base64(content: &str) -> Result<(), ProtocolError> {
    let letters = content.strip_suffix("==").or_else(|| content.strip_suffix('=')).unwrap_or(content);
    if !content.len().is_multiple_of(4) || !letters.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/') {
        return Err(invalid("the field `content` is no Base64".to_owned()));
    }
    // Four letters stand for three bytes, and what is left of a group for one byte less than it has letters.
    let byte_count = letters.len().saturating_mul(3) / 4;
    if byte_count > PackageMessageLimits::ICON_BYTES {
        return Err(invalid(format!("the field `content` holds {byte_count} bytes, more than {}", PackageMessageLimits::ICON_BYTES)));
    }
    Ok(())
}

/// Checks the answer to a request to try out a change.
fn check_change_outcome(outcome: &PreparePackageChangeOutcome) -> Result<(), ProtocolError> {
    match outcome {
        PreparePackageChangeOutcome::Prepared { effects, licenses, still_needed } => {
            check_count("effects", effects, PackageMessageLimits::INSTALLED_COUNT)?;
            effects.iter().try_for_each(check_effect)?;
            check_count("licenses", licenses, PackageMessageLimits::INSTALLED_COUNT)?;
            for demand in licenses {
                check_identity(&demand.package)?;
                check_optional("authors", demand.authors.as_deref(), PackageMessageLimits::SUMMARY_LENGTH)?;
                demand.license.as_ref().map_or(Ok(()), check_license)?;
            }
            check_count("stillNeeded", still_needed, PackageMessageLimits::CHANGE_COUNT)?;
            for package in still_needed {
                check_name("name", &package.name)?;
                check_not_empty("neededBy", package.needed_by.is_empty())?;
                check_names("neededBy", &package.needed_by, PackageMessageLimits::OWNER_COUNT)?;
            }
            Ok(())
        }
        PreparePackageChangeOutcome::Refused { reason } => check_refusal(reason),
        PreparePackageChangeOutcome::Cancelled => Ok(()),
        PreparePackageChangeOutcome::Failed { failure } => check_failure(failure),
    }
}

/// Checks what a change does to a package: it has a version before or afterwards.
fn check_effect(effect: &PackageEffect) -> Result<(), ProtocolError> {
    check_name("name", &effect.name)?;
    check_optional_name("versionBefore", effect.version_before.as_deref())?;
    check_optional_name("versionAfter", effect.version_after.as_deref())?;
    check_not_empty("versionAfter", effect.version_before.is_none() && effect.version_after.is_none())?;
    check_not_empty("frameworks", effect.frameworks.is_empty())?;
    check_names("frameworks", &effect.frameworks, PackageMessageLimits::FRAMEWORK_COUNT)
}

/// Checks why a change was refused.
fn check_refusal(reason: &PackageChangeRefusal) -> Result<(), ProtocolError> {
    match reason {
        PackageChangeRefusal::NotRestored | PackageChangeRefusal::NotSupported => Ok(()),
        PackageChangeRefusal::Obstacle { package_name, .. }
        | PackageChangeRefusal::NotInstalled { package_name }
        | PackageChangeRefusal::AlreadyInstalled { package_name } => check_name("packageName", package_name),
    }
}

/// Checks why a request failed.
fn check_failure(failure: &PackageFailure) -> Result<(), ProtocolError> {
    match failure {
        PackageFailure::NoSdk { requested_version, global_json_path } => {
            check_optional_name("requestedVersion", requested_version.as_deref())?;
            check_optional("globalJsonPath", global_json_path.as_deref(), PackageMessageLimits::PATH_LENGTH)
        }
        PackageFailure::SdkBroughtAlong { global_json_path } => check_length("globalJsonPath", global_json_path, PackageMessageLimits::PATH_LENGTH),
        PackageFailure::UnknownSource | PackageFailure::NotMapped => Ok(()),
        PackageFailure::Source { message, .. } | PackageFailure::Failed { message } => {
            check_length("message", message, PackageMessageLimits::DESCRIPTION_LENGTH)
        }
    }
}

/// Checks what is said against a version.
fn check_warnings(deprecation: Option<&PackageDeprecation>, vulnerabilities: &[PackageVulnerability]) -> Result<(), ProtocolError> {
    if let Some(deprecation) = deprecation {
        check_count("reasons", &deprecation.reasons, PackageMessageLimits::WARNING_COUNT)?;
        check_optional("message", deprecation.message.as_deref(), PackageMessageLimits::DESCRIPTION_LENGTH)?;
        if let Some(alternative) = &deprecation.alternative {
            check_name("name", &alternative.name)?;
            check_optional_name("versionRange", alternative.version_range.as_deref())?;
        }
    }
    check_count("vulnerabilities", vulnerabilities, PackageMessageLimits::WARNING_COUNT)?;
    vulnerabilities.iter().try_for_each(|vulnerability| check_optional_address("address", vulnerability.address.as_deref()))
}

/// Checks a license.
fn check_license(license: &PackageLicense) -> Result<(), ProtocolError> {
    match license {
        PackageLicense::Expression { expression, address } => {
            check_length("expression", expression, PackageMessageLimits::ADDRESS_LENGTH)?;
            check_optional_address("address", address.as_deref())
        }
        PackageLicense::File { address } => check_optional_address("address", address.as_deref()),
        PackageLicense::Address { address } => check_address("address", address),
    }
}

/// Checks the owners of a package.
fn check_owners(owners: &[PackageOwner]) -> Result<(), ProtocolError> {
    check_count("owners", owners, PackageMessageLimits::OWNER_COUNT)?;
    for owner in owners {
        check_name("name", &owner.name)?;
        check_optional_address("address", owner.address.as_deref())?;
    }
    Ok(())
}

/// Checks a version of a package.
fn check_identity(package: &PackageIdentity) -> Result<(), ProtocolError> {
    check_name("name", &package.name)?;
    check_name("version", &package.version)
}

/// Checks a list of at most `limit` names.
fn check_names(field: &str, names: &[String], limit: usize) -> Result<(), ProtocolError> {
    check_count(field, names, limit)?;
    names.iter().try_for_each(|name| check_name(field, name))
}

/// Checks something that names something: it is there, and not too long.
fn check_name(field: &str, name: &str) -> Result<(), ProtocolError> {
    check_not_empty(field, name.is_empty())?;
    check_length(field, name, PackageMessageLimits::NAME_LENGTH)
}

/// Checks a name if there is one.
fn check_optional_name(field: &str, name: Option<&str>) -> Result<(), ProtocolError> {
    name.map_or(Ok(()), |name| check_name(field, name))
}

/// Checks an address if there is one.
fn check_optional_address(field: &str, address: Option<&str>) -> Result<(), ProtocolError> {
    address.map_or(Ok(()), |address| check_address(field, address))
}

/// Checks that `address` leads to a server by `http` or `https`, and names no account. The error does not repeat the address, because it may hold a password.
fn check_address(field: &str, address: &str) -> Result<(), ProtocolError> {
    check_length(field, address, PackageMessageLimits::ADDRESS_LENGTH)?;
    let server = address
        .split_once("://")
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        // A browser takes a backslash for a slash.
        .and_then(|(_, rest)| rest.split(['/', '\\', '?', '#']).next());
    match server {
        None | Some("") => Err(invalid(format!("the field `{field}` is no address of a page"))),
        Some(server) if server.contains('@') => Err(invalid(format!("the field `{field}` is an address with an account"))),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/package_message_check.rs"]
mod tests;
