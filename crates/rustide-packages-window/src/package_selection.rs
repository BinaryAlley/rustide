//! The [`PackageSelection`] type.

use gpui::Task;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{PackageDetails, PackageLicense, PackageVersion};

use crate::{
    package_answers::{ListedVersions, PackageWords},
    package_page::{DetailsPage, PackagePage},
    package_trouble::PackageTrouble,
    package_version_number::PackageVersionNumber,
};

/// Something about the selected package, and how far it is.
#[derive(Debug)]
pub(crate) enum Loaded<Known> {
    /// Nobody has asked for it.
    NotAsked,
    /// It is asked for; dropping the task cancels that.
    Loading(#[expect(dead_code, reason = "the task is held only so that dropping it cancels the request")] Task<()>),
    /// It is known.
    Known(Known),
    /// It could not be found out.
    Failed(PackageTrouble),
}

impl<Known> Loaded<Known> {
    /// Returns it, if it is known.
    pub(crate) const fn known(&self) -> Option<&Known> {
        match self {
            Self::Known(known) => Some(known),
            Self::NotAsked | Self::Loading(_) | Self::Failed(_) => None,
        }
    }

    /// Returns why it could not be found out.
    pub(crate) const fn trouble(&self) -> Option<&PackageTrouble> {
        match self {
            Self::Failed(trouble) => Some(trouble),
            Self::NotAsked | Self::Loading(_) | Self::Known(_) => None,
        }
    }

    /// Returns whether it is asked for now.
    pub(crate) const fn is_loading(&self) -> bool {
        matches!(self, Self::Loading(_))
    }
}

/// The package whose details are shown (NUGET-020 to NUGET-026).
#[derive(Debug)]
pub(crate) struct PackageSelection {
    /// The name.
    pub(crate) name: String,
    /// The page on which it was selected.
    pub(crate) page: PackagePage,
    /// On whose behalf its details are asked for.
    pub(crate) origin: CommandOrigin,
    /// The version that the project has, if it has one.
    pub(crate) installed_version: Option<String>,
    /// The source in whose results it stands, if it was found.
    pub(crate) found_at: Option<String>,
    /// The version whose details are shown. `None` only until the versions are known.
    pub(crate) chosen_version: Option<String>,
    /// The versions of all sources, the newest first, each once.
    pub(crate) versions: Vec<PackageVersion>,
    /// How many versions were too many to be told.
    pub(crate) left_out_version_count: u32,
    /// The requests for the versions that are under way, by the names of the sources.
    pub(crate) version_requests: Vec<(String, Task<()>)>,
    /// Why a source has not told its versions.
    pub(crate) versions_trouble: Option<PackageTrouble>,
    /// What is known about the chosen version.
    pub(crate) details: Loaded<PackageDetails>,
    /// The source that has told the details, or `None` when they are from this computer.
    pub(crate) place: Option<String>,
    /// The README, or `None` in it when there is none.
    readme: Loaded<Option<PackageWords>>,
    /// The text of the license, or `None` in it when the package brings none.
    license: Loaded<Option<PackageWords>>,
}

impl PackageSelection {
    /// Creates the selection of the package `name` on `page`, on behalf of `origin`, of which nothing is known yet.
    pub(crate) const fn new(name: String, page: PackagePage, origin: CommandOrigin) -> Self {
        Self {
            name,
            page,
            origin,
            installed_version: None,
            found_at: None,
            chosen_version: None,
            versions: Vec::new(),
            left_out_version_count: 0,
            version_requests: Vec::new(),
            versions_trouble: None,
            details: Loaded::NotAsked,
            place: None,
            readme: Loaded::NotAsked,
            license: Loaded::NotAsked,
        }
    }

    /// Takes what the source `source` has said about the versions.
    pub(crate) fn take_versions(&mut self, source: &str, listed: Result<ListedVersions, PackageTrouble>) {
        self.version_requests.retain(|(name, _)| name != source);
        match listed {
            Ok(listed) => {
                self.left_out_version_count = self.left_out_version_count.max(listed.left_out_count);
                let all = self.versions.drain(..).chain(listed.versions);
                let mut numbered: Vec<_> = all.map(|version| (PackageVersionNumber::parse(&version.version), version)).collect();
                // The sort keeps the order of what is the same, so the version that was known first stays.
                numbered.sort_by(|(first, _), (second, _)| second.cmp(first));
                numbered.dedup_by(|(later, _), (kept, _)| later.is_some() && later == kept);
                self.versions = numbered.into_iter().map(|(_, version)| version).collect();
            }
            Err(PackageTrouble::NotFound) => {}
            Err(trouble) => self.versions_trouble = Some(trouble),
        }
    }

    /// Returns the highest version that is a release.
    pub(crate) fn latest_stable_version(&self) -> Option<&str> {
        self.versions.iter().find(|version| !version.is_prerelease).map(|version| version.version.as_str())
    }

    /// Returns the highest version before a release, if it is above every release (NUGET-022).
    pub(crate) fn latest_prerelease_version(&self) -> Option<&str> {
        self.versions.first().filter(|version| version.is_prerelease).map(|version| version.version.as_str())
    }

    /// Returns the text that belongs to `page`. The page of the details has none.
    pub(crate) const fn words(&self, page: DetailsPage) -> Option<&Loaded<Option<PackageWords>>> {
        match page {
            DetailsPage::Readme => Some(&self.readme),
            DetailsPage::License => Some(&self.license),
            DetailsPage::Details => None,
        }
    }

    /// Puts `words` where [`Self::words`] looks for them.
    pub(crate) fn set_words(&mut self, page: DetailsPage, words: Loaded<Option<PackageWords>>) {
        match page {
            DetailsPage::Readme => self.readme = words,
            DetailsPage::License => self.license = words,
            DetailsPage::Details => {}
        }
    }

    /// Forgets what is known about the version chosen before.
    pub(crate) fn forget_details(&mut self) {
        self.details = Loaded::NotAsked;
        self.place = None;
        self.readme = Loaded::NotAsked;
        self.license = Loaded::NotAsked;
    }

    /// Returns whether the package brings its license as a text of its own.
    pub(crate) fn has_license_text(&self) -> bool {
        self.details.known().is_some_and(|details| matches!(details.license, Some(PackageLicense::File { .. })))
    }

    /// Returns whether another version than the installed one is chosen, so that Update has something to do (NUGET-021).
    pub(crate) fn is_other_version_chosen(&self) -> bool {
        self.installed_version.is_some() && self.chosen_version.is_some() && self.installed_version != self.chosen_version
    }

    /// Returns whether something about the package is asked for now.
    pub(crate) const fn is_loading(&self) -> bool {
        !self.version_requests.is_empty() || self.details.is_loading() || self.readme.is_loading() || self.license.is_loading()
    }
}
