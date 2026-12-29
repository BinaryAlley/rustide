//! The question whether the licenses of packages are accepted (NUGET-033). Only a person answers it (NUGET-043).

use rustide_commands::CommandOrigin;
use rustide_host_protocol::{PackageLicense, PackageLicenseDemand};
use rustide_user_interface::{Question, QuestionAnswer, QuestionItem, QuestionKind};

use crate::packages_permission::ASK_PACKAGE_SOURCES;

/// The answer that accepts the licenses.
pub(crate) const ACCEPT: QuestionAnswer = QuestionAnswer { id: "accept", permissions: &[], is_default: false, is_way_out: false };

/// The answer after which nothing is changed.
pub(crate) const DECLINE: QuestionAnswer = QuestionAnswer { id: "decline", permissions: &[], is_default: true, is_way_out: true };

/// Whether the licenses of packages are accepted.
pub(crate) const ACCEPT_LICENSES: QuestionKind = QuestionKind {
    id: "packages.accept-licenses",
    description: "Whether the licenses of packages that are about to be installed are accepted.",
    answers: &[ACCEPT, DECLINE],
    user_only: Some("Only a person can accept the license of a package."),
};

/// Returns the question about `demands`, for a change of the project `project_name` that `origin` wants.
pub(crate) fn license_question(demands: &[PackageLicenseDemand], project_name: &str, origin: CommandOrigin) -> Question {
    let text = match demands.len() {
        1 => format!("A package wants its license accepted before it is added to {project_name}."),
        count => format!("{count} packages want their licenses accepted before they are added to {project_name}."),
    };
    Question {
        kind: ACCEPT_LICENSES.id,
        origin,
        title: "Accept Licenses".into(),
        text: text.into(),
        items: demands.iter().map(license_item).collect(),
        note: Some("If you decline, nothing is changed.".into()),
        labels: vec![(ACCEPT.id, "I Accept".into()), (DECLINE.id, "I Decline".into())],
    }
}

/// Returns the names and versions of the packages of `demands`, for a sentence.
pub(crate) fn demanding_packages(demands: &[PackageLicenseDemand]) -> String {
    let names: Vec<String> = demands.iter().map(|demand| format!("{} {}", demand.package.name, demand.package.version)).collect();
    names.join(", ")
}

/// Returns the line of `demand`: the package, and its license as a link where it has an address. An agent reads it only when it may know what a person has
/// found.
fn license_item(demand: &PackageLicenseDemand) -> QuestionItem {
    let item = QuestionItem::new(format!("{} {}", demand.package.name, demand.package.version));
    let (license, address) = match &demand.license {
        Some(PackageLicense::Expression { expression, address }) => (expression.as_str(), address.as_deref()),
        Some(PackageLicense::File { address }) => ("license text in the package", address.as_deref()),
        Some(PackageLicense::Address { address }) => (address.as_str(), Some(address.as_str())),
        None => ("names no license", None),
    };
    let described = item.with_detail(license.to_owned());
    let linked = match address {
        Some(address) => described.with_link(address.to_owned()),
        None => described,
    };
    linked.guarded(Some(&ASK_PACKAGE_SOURCES), "A package")
}

#[cfg(test)]
#[path = "../tests/unit/license_question.rs"]
mod tests;
