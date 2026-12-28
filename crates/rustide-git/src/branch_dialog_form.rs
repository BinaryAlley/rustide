//! The [`BranchDialogForm`] type: what the New Branch and Rename dialogs hold (GITBRANCH-040, GITBRANCH-041, GITBRANCH-050, GITBRANCH-071).

use gpui::App;
use rustide_commands::CommandArguments;
use rustide_user_interface::ModalDialog;
use serde_json::{Value, json};

use crate::{
    BranchList, RepositorySnapshot,
    branch_name::branch_name_problem,
    branch_picker_state::BranchTab,
    compared_commits_read::REMOTE_BRANCHES,
    git_operation::{BranchReference, shown_name},
    history_types::LOCAL_BRANCHES,
};

/// Which dialog is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BranchDialogKind {
    /// The dialog to create a branch (GITBRANCH-040).
    New,
    /// The dialog to rename the local branch `branch` (GITBRANCH-050).
    Rename {
        /// The branch's present name.
        branch: String,
        /// The branch on the server that it follows, if any.
        follows: Option<String>,
    },
}

/// What the base chosen in "Based on:" is (GITBRANCH-040, GITHISTORY-014, GITHISTORY-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BranchBaseKind {
    /// A branch of this repository, or the current branch.
    Branch,
    /// A base chosen before the branches were read, so that whether it is a local or a remote branch is not known yet (GITBRANCH-072).
    Pending,
    /// A tag, a commit or another revision that Git resolves.
    Revision,
}

/// The drop-down list of "Based on:" of the New Branch dialog (GITBRANCH-040).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BranchBaseList {
    /// Whether the list is open.
    pub(crate) is_open: bool,
    /// Which branches it shows.
    pub(crate) tab: BranchTab,
    /// The text of its filter box.
    pub(crate) filter: String,
}

impl Default for BranchBaseList {
    fn default() -> Self {
        Self { is_open: false, tab: BranchTab::Locals, filter: String::new() }
    }
}

/// What the open branch dialog holds. Its window only draws it (GITBRANCH-071).
#[derive(Debug)]
pub(crate) struct BranchDialogForm {
    /// Which dialog it is.
    pub(crate) kind: BranchDialogKind,
    /// The text of the name box, after spaces became hyphens while typing (GITBRANCH-041).
    pub(crate) name: String,
    /// The branch chosen in "Based on:", as the picker shows it, or a revision as Git names it, such as `refs/tags/v1` (GITBRANCH-073).
    pub(crate) base: String,
    /// Whether the chosen base is a branch on a server.
    pub(crate) is_base_remote: bool,
    /// Whether the chosen base is a branch, a base whose branches have not been read yet, or another revision (GITHISTORY-014, GITHISTORY-060).
    pub(crate) base_kind: BranchBaseKind,
    /// Whether "Checkout branch" is ticked.
    pub(crate) is_checkout_checked: bool,
    /// Whether "Track remote branch" was ticked or unticked by the user; `None` follows whether the names match.
    pub(crate) track_override: Option<bool>,
    /// The drop-down list of "Based on:".
    pub(crate) base_list: BranchBaseList,
    /// A message about the last failure that Git reported, which the next typing takes away (GITBRANCH-042).
    pub(crate) failure: Option<String>,
    /// The dialog's window, if there is a main window that it opens over.
    pub(crate) window: Option<ModalDialog>,
}

impl BranchDialogForm {
    /// Creates the form of the dialog to create a branch, based on `base` or else the current branch of `snapshot` (GITBRANCH-040).
    pub(crate) fn new_branch(listing: Option<&BranchList>, snapshot: &RepositorySnapshot, base: Option<BranchReference>) -> Self {
        let (base_name, is_base_remote, base_kind) = match base {
            Some(BranchReference::Remote(name)) => (name, true, if listing.is_none() { BranchBaseKind::Pending } else { BranchBaseKind::Branch }),
            Some(BranchReference::Local(name)) => {
                let kind =
                    if listing.is_none() && snapshot.branch.as_deref() != Some(name.as_str()) { BranchBaseKind::Pending } else { BranchBaseKind::Branch };
                (name, false, kind)
            }
            Some(BranchReference::Revision(name)) => (name, false, BranchBaseKind::Revision),
            None => {
                let current = snapshot.branch.clone().unwrap_or_default();
                let is_remote = listing.is_some_and(|listing| listing.remote_named(&current).is_some() && listing.local_named(&current).is_none());
                (current, is_remote, BranchBaseKind::Branch)
            }
        };
        Self {
            kind: BranchDialogKind::New,
            name: String::new(),
            base: base_name,
            is_base_remote,
            base_kind,
            is_checkout_checked: true,
            track_override: None,
            base_list: BranchBaseList::default(),
            failure: None,
            window: None,
        }
    }

    /// Creates the form of the dialog to rename the local branch `branch` of `snapshot` (GITBRANCH-050).
    pub(crate) fn rename(listing: Option<&BranchList>, branch: &str) -> Self {
        let follows = listing.and_then(|listing| listing.local_named(branch)).and_then(|found| found.follows.clone());
        Self {
            kind: BranchDialogKind::Rename { branch: branch.to_owned(), follows },
            name: branch.to_owned(),
            base: String::new(),
            is_base_remote: false,
            base_kind: BranchBaseKind::Branch,
            is_checkout_checked: false,
            track_override: None,
            base_list: BranchBaseList::default(),
            failure: None,
            window: None,
        }
    }

    /// Resolves a base that was chosen before the branches were read against `listing` and `snapshot` once they arrive (GITBRANCH-040, GITBRANCH-072).
    pub(crate) fn resolve_base(&mut self, listing: &BranchList, snapshot: &RepositorySnapshot) {
        if self.base_kind != BranchBaseKind::Pending {
            return;
        }
        if self.is_base_remote || listing.local_named(&self.base).is_some() || snapshot.branch.as_deref() == Some(self.base.as_str()) {
            self.base_kind = BranchBaseKind::Branch;
            return;
        }
        if listing.remote_named(&self.base).is_some() {
            self.is_base_remote = true;
            self.base_kind = BranchBaseKind::Branch;
            return;
        }
        self.base_kind = BranchBaseKind::Revision;
    }

    /// Closes the dialog's window, when it has one.
    pub(crate) fn close(&self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }

    /// Returns the branch that the rename dialog renames, if it is the rename dialog.
    pub(crate) fn renamed_branch(&self) -> Option<&str> {
        match &self.kind {
            BranchDialogKind::Rename { branch, .. } => Some(branch),
            BranchDialogKind::New => None,
        }
    }

    /// Takes the branch that the renamed branch follows from `listing`, once the branch list has arrived (GITBRANCH-050).
    pub(crate) fn update_follows(&mut self, listing: Option<&BranchList>) {
        let BranchDialogKind::Rename { branch, follows } = &mut self.kind else { return };
        if let Some(found) = listing.and_then(|listing| listing.local_named(branch)) {
            follows.clone_from(&found.follows);
        }
    }

    /// Returns the branch on the server that the renamed branch follows, if any.
    pub(crate) fn follows(&self) -> Option<&str> {
        match &self.kind {
            BranchDialogKind::Rename { follows, .. } => follows.as_deref(),
            BranchDialogKind::New => None,
        }
    }

    /// Returns whether "Track remote branch" is shown: only for a remote base (GITBRANCH-040).
    pub(crate) fn is_track_visible(&self) -> bool {
        matches!(self.kind, BranchDialogKind::New) && self.is_base_remote
    }

    /// Returns whether the new branch follows the remote branch it starts at (GITBRANCH-040).
    pub(crate) fn is_track_checked(&self) -> bool {
        if !self.is_track_visible() {
            return false;
        }
        self.track_override.unwrap_or_else(|| self.name_matches_base())
    }

    /// Returns whether the new name is the name of the remote branch without the remote's name before it.
    fn name_matches_base(&self) -> bool {
        self.base.split_once('/').map_or(self.base.as_str(), |(_, rest)| rest) == self.name
    }

    /// Returns the sentence that the dialog shows below its name box, if there is one (GITBRANCH-041).
    pub(crate) fn message(&self, listing: Option<&BranchList>, snapshot: &RepositorySnapshot) -> Option<String> {
        if let Some(failure) = &self.failure {
            return Some(failure.clone());
        }
        self.validation_problem(listing, snapshot)
    }

    /// Returns what is wrong with the name and base, in a sentence of our own words, if anything is (GITBRANCH-041).
    fn validation_problem(&self, listing: Option<&BranchList>, snapshot: &RepositorySnapshot) -> Option<String> {
        if self.name.is_empty() {
            return None;
        }
        let mut locals: Vec<&str> =
            listing.map_or_else(Vec::new, |listing| listing.branches.iter().filter(|branch| !branch.is_remote).map(|branch| branch.name.as_str()).collect());
        if let Some(current) = snapshot.branch.as_deref()
            && !locals.contains(&current)
        {
            locals.push(current);
        }
        let ignored = self.renamed_branch();
        let problem = branch_name_problem(&self.name, &locals, ignored);
        if problem.is_some() {
            return problem;
        }
        if matches!(self.kind, BranchDialogKind::New) && !self.is_base_there(listing, snapshot) {
            return Some(if self.base.is_empty() { "Choose the branch to start at.".to_owned() } else { format!("There is no branch named {}.", self.base) });
        }
        None
    }

    /// Returns whether the chosen base branch exists.
    fn is_base_there(&self, listing: Option<&BranchList>, snapshot: &RepositorySnapshot) -> bool {
        if self.base.is_empty() {
            return false;
        }
        match self.base_kind {
            BranchBaseKind::Revision => return true,
            BranchBaseKind::Pending if listing.is_none() => return true,
            BranchBaseKind::Branch | BranchBaseKind::Pending => {}
        }
        let is_in_listing = listing.is_some_and(|listing| match self.base_kind {
            BranchBaseKind::Pending => listing.local_named(&self.base).is_some() || listing.remote_named(&self.base).is_some(),
            BranchBaseKind::Revision => true,
            BranchBaseKind::Branch if self.is_base_remote => listing.remote_named(&self.base).is_some(),
            BranchBaseKind::Branch => listing.local_named(&self.base).is_some(),
        });
        is_in_listing || (!self.is_base_remote && snapshot.branch.as_deref() == Some(self.base.as_str()))
    }

    /// Returns whether "Create" or "Rename" can be pressed (GITBRANCH-040, GITBRANCH-041).
    pub(crate) fn is_confirm_enabled(&self, listing: Option<&BranchList>, snapshot: &RepositorySnapshot) -> bool {
        !self.name.is_empty() && self.validation_problem(listing, snapshot).is_none()
    }

    /// Returns the chosen base as the dialog shows it (GITBRANCH-040).
    pub(crate) fn shown_base(&self) -> &str {
        shown_name(&self.base)
    }

    /// Returns the name of the chosen base that no other branch or tag has, for pressing "Create" (GITBRANCH-073). A base whose branches are not read yet, and
    /// a revision, keep the name that they were chosen by.
    pub(crate) fn whole_base(&self) -> String {
        if self.base.is_empty() {
            String::new()
        } else if self.is_base_remote {
            format!("{REMOTE_BRANCHES}{}", self.base)
        } else {
            match self.base_kind {
                BranchBaseKind::Branch => format!("{LOCAL_BRANCHES}{}", self.base),
                BranchBaseKind::Pending | BranchBaseKind::Revision => self.base.clone(),
            }
        }
    }

    /// Returns the arguments of `git.new-branch` that press "Create" (GITBRANCH-042).
    pub(crate) fn creation_arguments(&self) -> CommandArguments {
        CommandArguments::default()
            .with("name", self.name.clone())
            .with("based-on", self.base.clone())
            .with("checkout", self.is_checkout_checked.to_string())
            .with("track", self.is_track_checked().to_string())
    }

    /// Returns the arguments of `git.rename-branch` that press "Rename", with the whole name of the branch (GITBRANCH-050, GITBRANCH-073).
    pub(crate) fn rename_arguments(&self) -> CommandArguments {
        let branch = self.renamed_branch().map_or_else(String::new, |branch| format!("{LOCAL_BRANCHES}{branch}"));
        CommandArguments::default().with("branch", branch).with("name", self.name.clone())
    }

    /// Returns the note of the rename dialog about the branch on a server, if the branch follows one (GITBRANCH-050).
    pub(crate) fn note(&self) -> Option<String> {
        self.follows().map(|follows| format!("The branch {follows} on the server keeps its old name."))
    }

    /// Returns the dialog as the state `git.branch-dialog` (GITBRANCH-071).
    pub(crate) fn to_json(&self, listing: Option<&BranchList>, snapshot: &RepositorySnapshot) -> Value {
        let is_enabled = self.is_confirm_enabled(listing, snapshot);
        let message = self.message(listing, snapshot);
        match &self.kind {
            BranchDialogKind::New => json!({
                "kind": "new",
                "name": self.name,
                "basedOn": self.shown_base(),
                "isBaseRemote": self.is_base_remote,
                "isCheckoutChecked": self.is_checkout_checked,
                "isTrackVisible": self.is_track_visible(),
                "isTrackChecked": self.is_track_checked(),
                "message": message,
                "isCreateEnabled": is_enabled,
                "baseList": {
                    "isOpen": self.base_list.is_open,
                    "tab": self.base_list.tab.name(),
                    "filter": self.base_list.filter,
                },
            }),
            BranchDialogKind::Rename { branch, follows } => json!({
                "kind": "rename",
                "branch": branch,
                "name": self.name,
                "follows": follows,
                "note": self.note(),
                "message": message,
                "isRenameEnabled": is_enabled,
            }),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/branch_dialog_form.rs"]
mod tests;
