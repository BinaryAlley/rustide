//! Git in Rustide: reads the state of the solution's repository with the installed Git program (ADR 0005), keeps it up to date, and runs what the user does
//! with it.
//!
//! [`RepositoryReader`] and [`OperationRunner`] are where the rest of the crate meets Git. Everything that shows something about the repository takes it from
//! one [`RepositorySnapshot`], so all parts show the same state (GITBASE-010).

mod accepted_merge;
mod agent_operations;
mod agent_paths;
mod agent_reach;
mod annotate_commands;
mod annotated_lines;
mod annotation_block;
mod annotation_read;
mod annotation_reading;
mod annotation_tab;
mod annotations;
mod author_image_downloader;
mod author_picture_url;
mod author_pictures;
mod bar_message;
mod branch;
mod branch_commands;
mod branch_dialog_form;
mod branch_dialog_view;
mod branch_list;
mod branch_name;
mod branch_picker;
mod branch_picker_state;
mod branch_question;
mod branch_read;
mod branch_reading;
mod branches_data;
mod change_marks;
mod changed_file;
mod changed_file_telling;
mod changes_commands;
mod changes_filter;
mod changes_model;
mod changes_questions;
mod changes_rows;
mod changes_selection;
mod changes_view;
mod changes_window;
mod command_words;
mod commit_cancellation;
mod commit_date;
mod commit_details_files;
mod commit_details_pane;
mod commit_file;
mod commit_file_tree;
mod commit_files;
mod commit_files_state;
mod commit_message_files;
mod commit_messages;
mod committed_file;
mod committed_version;
mod compare_commands;
mod compare_conflict;
mod compared_commits;
mod compared_commits_access;
mod compared_commits_commands;
mod compared_commits_read;
mod compared_commits_state;
mod compared_commits_tab;
mod compared_commits_view;
mod compared_files_layout;
mod compared_versions;
mod conflict_bars;
mod difference_commands;
mod files_section;
mod git_commands;
mod git_configuration;
mod git_menu;
mod git_message;
mod git_operation;
mod git_program;
mod git_service;
mod git_service_options;
mod git_settings;
mod git_status_bar;
mod git_version;
mod github_commit;
mod history_author;
mod history_commands;
mod history_comparison;
mod history_details_tab;
mod history_dialogs;
mod history_filter;
mod history_graph;
mod history_questions;
mod history_read;
mod history_tree;
mod history_types;
mod history_window;
mod identity;
mod identity_dialog;
mod identity_form;
mod ignore_rules;
mod index_comparison;
mod index_part;
mod index_part_run;
mod index_stage;
mod known_repository;
mod merge_block_colors;
mod merge_commands;
mod merge_editor_tab;
mod merge_editor_view;
mod merge_look;
mod merge_part;
mod merge_questions;
mod merge_reading;
mod merge_result;
mod merge_rows;
mod merge_run;
mod merge_state;
mod named_places;
mod ongoing_operation;
mod operation_command;
mod operation_files;
mod operation_kind;
mod operation_list;
mod operation_progress;
mod operation_run;
mod operation_runner;
mod peek_difference;
#[cfg(feature = "perf")]
mod perf;
mod previous_version;
mod program_starter;
mod reading_guard;
mod remote;
mod remote_ahead;
mod remotes_dialog;
mod repository_hooks;
mod repository_path;
mod repository_picker;
mod repository_read;
mod repository_reader;
mod repository_reading;
mod repository_snapshot;
mod repository_state;
mod repository_status;
mod result_place;
mod returning_tabs;
mod running_program;
mod saving_before_operation;
mod segment_lengths;
mod server_commit;
mod server_questions;
mod solution_explorer;
mod solution_explorer_status;
mod staged_rows;
mod stash;
mod stash_details;
mod stash_questions;
mod stored_text;
mod tab_repository;
mod taken_parts;
mod taken_sides;
mod untold_operations;
mod work_tree_before;

#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;

pub use accepted_merge::AcceptedMerge;
pub use annotated_lines::{AnnotatedCommit, AnnotatedLines, AnnotationRequest, PreviousVersion};
pub use author_image_downloader::AuthorImageDownloader;
pub use branch::{Branch, BranchCommit, UniqueCommits};
pub use branch_list::BranchList;
pub use branch_reading::BranchListing;
pub use changed_file::{ChangeKind, ChangeSection, ChangedFile, ConflictKind};
pub use changes_window::{GIT_CHANGES_WINDOW, register_git_changes_window};
pub use commit_file::CommitFile;
pub use committed_version::CommittedVersion;
pub use compared_commits::{ComparedCommits, ComparedEnd, ComparedNames, ComparedWay};
pub use git_commands::COMMIT;
pub use git_configuration::GitConfiguration;
pub use git_message::GitMessage;
pub use git_operation::{
    BranchReference, CommitScope, ConflictSide, FailureReason, GitOperation, IdentityScope, OperationOutcome, OperationReport, ResetMode, StashApplyMode,
    StashKind, StashReapply, SwitchKind,
};
pub use git_program::GitProgram;
pub use git_service::GitService;
pub use git_service_options::GitServiceOptions;
pub use git_settings::{
    ALLOW_FORCE_PUSH, ASK_BEFORE_USING_UNSAVED_FILES, BRANCHES_FROM_MERGE_BASE, CHANGES_FILTER_SHOWN, CHANGES_LIST_VIEW,
    CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER, COMMIT_ALL_INCLUDES_NEW_FILES, COMMIT_CHANGES_AFTER_MERGE, DOWNLOAD_AUTHOR_IMAGES,
    OPEN_FILE_AS_DEFAULT_ACTION, RESTORE_GIT_REPOSITORY_WINDOW, SHOW_TOOLBAR_FETCH, SHOW_TOOLBAR_PULL, SHOW_TOOLBAR_PUSH, SHOW_TOOLBAR_SYNC,
};
pub use git_version::GitVersion;
pub use history_types::{
    BranchInfo, CommitLabel, CommitLabelKind, CommitPerson, CommitSets, HistoryCommit, HistoryReading, HistoryRequest, RefsReading, TagInfo,
};
pub use history_window::{GitRepositoryWindow, register_git_repository_window};
pub use index_part::IndexPart;
pub use index_stage::IndexStage;
pub use merge_result::{HeadingBox, MergeResult, PlannedClick, SegmentState, StepsToTake, side_name};
pub use ongoing_operation::{OngoingOperation, OngoingOperationKind, OperationStep};
pub use operation_progress::OperationProgress;
pub use operation_runner::{OperationRunner, RunningOperation};
#[cfg(feature = "perf")]
pub use perf::{StateTakeoverWork, measure_state_takeover};
pub use program_starter::{ProgramStarter, SystemProgramStarter};
pub use remote::Remote;
pub use remote_ahead::RemoteAhead;
pub use repository_path::RepositoryPath;
pub use repository_reader::{RepositoryReader, RunningAnnotationRead, RunningBranchRead, RunningComparedRead, RunningRead};
pub use repository_reading::RepositoryReading;
pub use repository_snapshot::{CommitCounts, FollowedBranch, LastCommit, RepositorySnapshot};
pub use result_place::{BlockChoice, BlockDirection, ResultPlace};
pub use server_commit::ServerCommit;
pub use stash::Stash;
pub use stored_text::StoredText;
pub use taken_sides::TakenSides;
