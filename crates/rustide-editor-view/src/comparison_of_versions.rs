//! The [`ComparisonOfVersions`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, Entity, WeakEntity};
use rustide_user_interface::{DocumentEntry, DocumentWell, FileAccess, main_document_well};

use crate::{
    ComparedFileList, ComparisonDocument, ComparisonWithFile, EarlierText, StepDirection, VersionName,
    comparison_access::number_of_name,
    comparison_document::{RightSource, RightText},
    comparison_file_list::PlaceInFileList,
};

/// A comparison of two versions of a file of which neither is the file itself, for whoever shows it in a tab of its own beside a list of files (COMPARE-073).
///
/// # The contract
///
/// A feature provides both texts, or why there is none, which it has read in the background, with the path that the file has in each version and what the
/// version is called. When a version has no text to show, its [`crate::SameVersionCheck`] says whether the other version is the same; the path that it is
/// asked about is then that of the version at the right, which no file on the disk has to have.
/// [`Self::create`] makes the view of the comparison and opens no tab: the feature draws the view inside its own document view and returns it from
/// [`rustide_user_interface::DocumentView::held_view`], with what is written there about passing on. For another file it creates another one and drops this.
///
/// It gets in return: the view with its upper line, its modes and options, and every command of comparisons and the state `comparison.active` while the
/// feature's tab is the active one. Neither text can be edited, and no document is opened or kept for them. The view hands the focus that it gets on to the
/// side with the keyboard. The editor knows nothing about where the versions are from.
///
/// A feature without a tab of its own shows the comparison with [`Self::open_kept_as`], and hands in other versions later with
/// [`ComparisonDocument::take_versions`].
///
/// A feature with a list of files makes the view with [`Self::create_in_list`] instead, so that F8 goes on from file to file ([`ComparedFileList`]).
///
/// For an agent the rules of [`ComparisonWithFile`] hold: whoever creates one for it has asked [`FileAccess::follow`] about both paths before, in the
/// background, and creates it on behalf of the agent (COMPARE-105).
#[derive(Debug, Clone)]
pub struct ComparisonOfVersions {
    /// The version at the left.
    pub left: ComparedVersion,
    /// The version at the right.
    pub right: ComparedVersion,
}

/// One version of a file.
#[derive(Debug, Clone)]
pub struct ComparedVersion {
    /// The full path that the file has in this version. Its extension tells the language.
    pub path: PathBuf,
    /// What the version is called, such as the short id of a commit.
    pub version: VersionName,
    /// What it is: a text, or why there is none.
    pub text: EarlierText,
}

impl ComparisonOfVersions {
    /// Creates the view of the comparison.
    ///
    /// # Errors
    ///
    /// Returns why there is none: an agent wants it that may not use one of the paths, or there is no main window.
    pub fn create(self, app: &mut App) -> Result<Entity<ComparisonDocument>, String> {
        // It is in no tab of its own, so nothing finds it by this.
        let identifier = PathBuf::from(format!("comparison:held:{}", self.right.path.display()));
        let well = self.well(app)?;
        Ok(self.create_as(identifier, &well, app))
    }

    /// Shows the comparison in a tab, or in the tab that shows the comparison of this file kept under `name`, such as that of the staged version, whichever
    /// versions these were then. The one that is there takes the versions over (COMPARE-051). The title has `commit` after it, the short id of the commit that
    /// the right version is of, if there is one (COMPARE-011). Agents read neither `name` nor `commit` from the tab (COMPARE-105). Returns the comparison, so
    /// that whoever has the versions can hand in others later.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::create`] returns.
    pub fn open_kept_as(self, name: &str, commit: Option<&str>, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let well = self.well(app)?;
        let identifier = Self::kept_identifier(&self.right.path, name, app);
        let shown = well.read(app).find(&identifier).and_then(|entry| entry.view().clone().downcast::<ComparisonDocument>().ok());
        if let Some(view) = shown {
            view.update(app, |known, context| known.take_versions(self, context));
            well.update(app, |open, context| open.activate(&identifier, context)).map_err(|error| error.to_string())?;
            return Ok(view.downgrade());
        }
        let view = self.create_as(identifier, &well, app);
        if let Some(commit) = commit {
            view.update(app, |created, _| created.name_commit(commit));
        }
        let entry = DocumentEntry::new(&view, app);
        well.update(app, |open, context| open.open_as_preview(entry, context));
        Ok(view.downgrade())
    }

    /// Returns what [`Self::open_kept_as`] keeps the tab as whose right version has the file at `path`, for a tab that comes back
    /// ([`rustide_user_interface::ReturningTab::identifier`]).
    pub fn kept_identifier(path: &Path, name: &str, app: &mut App) -> PathBuf {
        PathBuf::from(format!("comparison:{}:versions:{}", number_of_name(name, app), path.display()))
    }

    /// Creates the view of the comparison as [`Self::create`] does, of a file in `list` that was gone to in `direction`: forwards it begins at its first
    /// difference, backwards at its last one (COMPARE-041).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::create`] returns.
    pub fn create_in_list(self, list: Rc<dyn ComparedFileList>, direction: StepDirection, app: &mut App) -> Result<Entity<ComparisonDocument>, String> {
        let comparison = self.create(app)?;
        // The differences are found in the background, so none is shown yet.
        comparison.update(app, |view, _| {
            view.in_list = Some(PlaceInFileList::new(list));
            view.begins_going = direction;
        });
        Ok(comparison)
    }

    /// Returns the tabs that the comparison belongs to.
    ///
    /// # Errors
    ///
    /// Returns that an agent wants it that may not use one of the paths, or that there is no main window.
    fn well(&self, app: &App) -> Result<Entity<DocumentWell>, String> {
        let access = FileAccess::now(app);
        access.check(&self.left.path, None)?;
        access.check(&self.right.path, None)?;
        main_document_well(app).ok_or_else(|| "There is no window to show a comparison in.".to_owned())
    }

    /// Creates the view of the comparison, kept as `identifier` beside the tabs of `well`.
    fn create_as(self, identifier: PathBuf, well: &Entity<DocumentWell>, app: &mut App) -> Entity<ComparisonDocument> {
        let Self { left, right } = self;
        let comparison =
            ComparisonWithFile { file: right.path, earlier_path: left.path, earlier_version: left.version, earlier_text: left.text, version: right.version };
        app.new(|context| ComparisonDocument::new(comparison, (identifier, RightText::Version), RightSource::Version(right.text), well, context))
    }
}
