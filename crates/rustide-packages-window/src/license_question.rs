//! The question whether the licenses of packages are accepted (NUGET-033). Only a person answers it (NUGET-043).

use gpui::size;
use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_host_protocol::{PackageLicense, PackageLicenseDemand};
use rustide_user_interface::{Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionLook, to_pixels};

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

/// How the dialog looks.
pub(crate) const LICENSE_LOOK: QuestionLook = QuestionLook {
    size: |theme| size(to_pixels(theme.metrics.packages_licenses_width), to_pixels(theme.metrics.packages_licenses_height)),
    can_copy: false,
    check_box: None,
};

/// Returns the question about `demands`, for a change of the project `project_name` that `origin` wants. An agent needs `needs` to read its lines.
pub(crate) fn license_question(demands: &[PackageLicenseDemand], project_name: &str, origin: CommandOrigin, needs: &ReadingNeeds) -> Question {
    let text = match demands.len() {
        1 => format!("A package wants its license accepted before it is added to {project_name}."),
        count => format!("{count} packages want their licenses accepted before they are added to {project_name}."),
    };
    Question {
        kind: ACCEPT_LICENSES.id,
        origin,
        title: "License Acceptance".into(),
        text: text.into(),
        items: demands.iter().flat_map(|demand| license_items(demand, needs)).collect(),
        note: Some("I Accept means that you agree to the license of each package above. If you do not agree to one of them, choose I Decline: then nothing is changed.".into()),
        labels: vec![(ACCEPT.id, "I Accept".into()), (DECLINE.id, "I Decline".into())],
    }
}

/// Returns the names and versions of the packages of `demands`, for a sentence.
pub(crate) fn demanding_packages(demands: &[PackageLicenseDemand]) -> String {
    let names: Vec<String> = demands.iter().map(|demand| format!("{} {}", demand.package.name, demand.package.version)).collect();
    names.join(", ")
}

/// Returns the lines of `demand`: the package, who wrote it, and its license as a link by its short name where it has an address. An agent reads them only with
/// `needs`.
fn license_items(demand: &PackageLicenseDemand, needs: &ReadingNeeds) -> Vec<QuestionItem> {
    let name = QuestionItem::new(demand.package.name.clone()).bold();
    let authors = demand.authors.as_ref().map(|authors| QuestionItem::new(format!("Author(s): {authors}")));
    let (license, address) = match &demand.license {
        Some(PackageLicense::Expression { expression, address }) => (expression.as_str(), address.as_deref()),
        Some(PackageLicense::File { address }) => ("a text in the package", address.as_deref()),
        Some(PackageLicense::Address { address }) => ("View License", Some(address.as_str())),
        None => ("none is named", None),
    };
    let described = QuestionItem::new("License:").with_detail(license.to_owned());
    let linked = match address {
        Some(address) => described.with_link(address.to_owned()),
        None => described,
    };
    let guard = |item: QuestionItem| item.guarded(needs.clone(), "A line about a package");
    [Some(name), authors, Some(linked)].into_iter().flatten().map(guard).collect()
}

#[cfg(test)]
#[path = "../tests/unit/license_question.rs"]
mod tests;
