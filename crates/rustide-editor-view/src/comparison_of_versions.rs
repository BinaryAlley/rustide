//! The [`ComparisonOfVersions`] type.

use std::{path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, Entity, SharedString};
use rustide_user_interface::{FileAccess, main_document_well};

use crate::{
    ComparedFileList, ComparisonDocument, ComparisonWithFile, EarlierText, StepDirection,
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
    pub version: SharedString,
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
        let Self { left, right } = self;
        let access = FileAccess::now(app);
        access.check(&left.path, None)?;
        access.check(&right.path, None)?;
        let well = main_document_well(app).ok_or_else(|| "There is no window to show a comparison in.".to_owned())?;
        // It is in no tab of its own, so nothing finds it by this.
        let identifier = PathBuf::from(format!("comparison:held:{}", right.path.display()));
        let comparison =
            ComparisonWithFile { file: right.path, earlier_path: left.path, earlier_version: left.version, earlier_text: left.text, version: right.version };
        Ok(app.new(|context| ComparisonDocument::new(comparison, (identifier, RightText::Version), RightSource::Version(right.text), &well, context)))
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
}
