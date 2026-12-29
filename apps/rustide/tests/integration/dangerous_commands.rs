//! The decision about every command of the [`Workbench`] whether agents may run it (AGENTS.md rule 63, ADR 0006).
//!
//! A new command fails the first test until it is added to one of the five lists here. Whoever adds it decides by ADR 0006, point 1: a command is dangerous
//! when what it does cannot be undone, can cause harm or asks the user first, and when in doubt. Every kind of question is decided in the same way, answer by
//! answer: its dangerous answers need the permissions that what follows from them needs, and the way out needs none (QUESTION-062, QUESTION-063).

use std::collections::{BTreeMap, BTreeSet};

use gpui::{App, TestAppContext};
use rustide::Workbench;
use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, answer_request};
use rustide_commands::{
    AgentAccess, AgentPermission, Command, CommandArguments, CommandAvailability, CommandId, CommandOrigin, CommandOutcome, PermissionNeed,
};
use rustide_containers_window::{READ_CONTAINER_CONTENTS, REMOVE_CONTAINERS_AND_IMAGES, RUN_CONTAINERS};
use rustide_git::COMMIT;
use rustide_packages_window::ASK_PACKAGE_SOURCES;
use rustide_user_interface::{
    CHANGE_CLOSED_FILES, CommandDispatcher, DELETE_FILES, DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, OPEN_SOLUTIONS, PUSH, QuestionKind, QuestionService,
    READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RENAME_AND_MOVE_FILES, RUN_PROGRAMS,
};
use rustide_workspace::HostLaunchOptions;

use crate::workbench::git_that_reads_nothing;

/// The commands agents may always run: what they change is shown only, or can be taken back.
const HARMLESS: &[&str] = &[
    "breakpoints.add-to-group",
    "breakpoints.add-to-new-group",
    "breakpoints.cancel-dialog",
    "breakpoints.confirm-dialog",
    "breakpoints.delete",
    "breakpoints.edit-labels",
    "breakpoints.export-selected",
    "breakpoints.export-shown",
    "breakpoints.focus-search",
    "breakpoints.go-to-disassembly",
    "breakpoints.go-to-source",
    "breakpoints.move-column",
    "breakpoints.open-columns-menu",
    "breakpoints.open-new-menu",
    "breakpoints.redo",
    "breakpoints.search",
    "breakpoints.select-all",
    "breakpoints.select-row",
    "breakpoints.set-column-width",
    "breakpoints.set-dialog-text",
    "breakpoints.show-later-column",
    "breakpoints.sort",
    "breakpoints.toggle-column",
    "breakpoints.toggle-group",
    "breakpoints.undo",
    "build.batch-build",
    "build.cancel",
    "build.close-configuration-list",
    "build.close-configuration-manager",
    "build.close-platform-list",
    "build.configuration-list",
    "build.configuration-manager",
    "build.edit-cancel-rename",
    "build.edit-close",
    "build.edit-select",
    "build.edit-set-name",
    "build.edit-set-remove-from-projects",
    "build.edit-start-rename",
    "build.manager-choose-project-configuration",
    "build.manager-choose-project-platform",
    "build.manager-close-list",
    "build.manager-open-project-configuration-list",
    "build.manager-open-project-platform-list",
    "build.manager-open-solution-configuration-list",
    "build.manager-open-solution-platform-list",
    "build.manager-select-project",
    "build.manager-set-column-width",
    "build.manager-sort-column",
    "build.manager-toggle-build",
    "build.new-configuration-cancel",
    "build.new-configuration-set-copy-from",
    "build.new-configuration-set-create-project-configurations",
    "build.new-configuration-set-name",
    "build.new-platform-cancel",
    "build.new-platform-set-copy-from",
    "build.new-platform-set-create-project-platforms",
    "build.new-platform-set-name",
    "build.platform-list",
    "build.set-project-context",
    "comparison.compare-files",
    "comparison.go-to-difference",
    "comparison.next-difference",
    "comparison.previous-difference",
    "comparison.read-again",
    "comparison.set-view-mode",
    "comparison.show-inline",
    "comparison.show-left-only",
    "comparison.show-options",
    "comparison.show-right-only",
    "comparison.show-side-by-side",
    "comparison.switch-side",
    "comparison.toggle-ignore-trim-whitespace",
    "comparison.toggle-staging-controls",
    "comparison.toggle-summary",
    "comparison.toggle-synchronized-views",
    "debug.add-exception",
    "debug.add-to-breakpoint-group",
    "debug.add-to-new-breakpoint-group",
    "debug.breakpoint-actions",
    "debug.breakpoint-conditions",
    "debug.breakpoint-settings",
    "debug.close-linked-browsers-list",
    "debug.close-start-list",
    "debug.cancel-startup-page",
    "debug.close-startup-item-list",
    "debug.copy-startup-page-profile",
    "debug.delete-startup-page-profile",
    "debug.end-startup-page-rename",
    "debug.move-startup-page-row",
    "debug.new-startup-page-profile",
    "debug.rename-startup-page-profile",
    "debug.select-startup-page-profile",
    "debug.select-startup-page-row",
    "debug.set-startup-page-action",
    "debug.set-startup-page-choice",
    "debug.set-startup-page-project",
    "debug.share-startup-page-profile",
    "debug.type-startup-page-name",
    "debug.delete-exception",
    "debug.disable-breakpoint",
    "debug.edit-breakpoint-labels",
    "debug.export-breakpoint",
    "debug.insert-conditional-breakpoint",
    "debug.insert-dependent-breakpoint",
    "debug.insert-temporary-breakpoint",
    "debug.insert-tracepoint",
    "debug.linked-browsers-list",
    "debug.new-breakpoint-group",
    "debug.remove-breakpoint",
    "debug.restore-exception-defaults",
    "debug.select-startup-item",
    "debug.select-web-browser",
    "debug.set-breakpoint",
    "debug.set-current-frame",
    "debug.set-exception-break",
    "debug.set-exception-continue",
    "debug.show-next-statement",
    "debug.show-threads-in-source",
    "debug.start-list",
    "debug.toggle-breakpoint",
    "debug.toggle-css-hot-reload",
    "debug.toggle-linked-browsers",
    "debug.toggle-script-debugging",
    "completion.close",
    "completion.commit",
    "completion.commit-item",
    "completion.commit-or-new-line",
    "completion.filter-classes",
    "completion.filter-constants",
    "completion.filter-delegates",
    "completion.filter-enum-members",
    "completion.filter-enums",
    "completion.filter-events",
    "completion.filter-extension-methods",
    "completion.filter-fields",
    "completion.filter-interfaces",
    "completion.filter-keywords",
    "completion.filter-locals-and-parameters",
    "completion.filter-methods",
    "completion.filter-namespaces",
    "completion.filter-properties",
    "completion.filter-snippets",
    "completion.filter-structures",
    "completion.scroll",
    "completion.select-item",
    "completion.select-next",
    "completion.select-next-page",
    "completion.select-previous",
    "completion.select-previous-page",
    "completion.toggle-expander",
    "call-stack.find-next",
    "call-stack.find-previous",
    "call-stack.move-column",
    "call-stack.search",
    "call-stack.select-all",
    "call-stack.select-row",
    "call-stack.set-column-width",
    "call-stack.show-external-code",
    "call-stack.switch-to-frame",
    "call-stack.view-all-threads",
    "containers.clear-logs",
    "containers.collapse-all",
    "containers.copy-full-tag",
    "containers.move-column",
    "containers.refresh",
    "containers.refresh-logs",
    "containers.select-container",
    "containers.select-group",
    "containers.select-image",
    "containers.set-column-width",
    "containers.show-all-containers",
    "containers.show-containers",
    "containers.show-details",
    "containers.show-environment",
    "containers.show-files",
    "containers.show-images",
    "containers.show-labels",
    "containers.show-layers",
    "containers.show-logs",
    "containers.show-only-solution-containers",
    "containers.show-ports",
    "containers.show-volumes",
    "containers.toggle-group",
    "containers.toggle-log-stream",
    "debug.memory-profiler",
    "diagnostic-tools.close-information",
    "diagnostic-tools.close-menu",
    "diagnostic-tools.go-to-source",
    "diagnostic-tools.move-event-column",
    "diagnostic-tools.move-splitter",
    "diagnostic-tools.open-filter-menu",
    "diagnostic-tools.open-graphs-menu",
    "diagnostic-tools.open-tools-menu",
    "diagnostic-tools.reset-view",
    "diagnostic-tools.scroll-to",
    "diagnostic-tools.search-events",
    "diagnostic-tools.select-event",
    "diagnostic-tools.select-stretch",
    "diagnostic-tools.select-time",
    "diagnostic-tools.set-event-column-width",
    "diagnostic-tools.settings",
    "diagnostic-tools.show-counters",
    "diagnostic-tools.show-cpu-usage",
    "diagnostic-tools.show-events",
    "diagnostic-tools.show-memory-usage",
    "diagnostic-tools.show-output",
    "diagnostic-tools.show-summary",
    "diagnostic-tools.toggle-counters",
    "diagnostic-tools.toggle-cpu-usage",
    "diagnostic-tools.toggle-event-kind",
    "diagnostic-tools.toggle-graph",
    "diagnostic-tools.toggle-memory-usage",
    "diagnostic-tools.zoom-in",
    "diagnostic-tools.zoom-out",
    "diagnostic-tools.zoom-to-selection",
    "edit.add-task-list-shortcut",
    "edit.apply-previewed-changes",
    "edit.apply-quick-action",
    "edit.cancel-go-to-line",
    "edit.cancel-previewed-changes",
    "edit.cancel-quick-actions",
    "edit.cancel-rename",
    "edit.close-quick-info",
    "edit.close-redo-list",
    "edit.close-undo-list",
    "edit.collapse-to-definitions",
    "edit.comment-selection",
    "edit.complete-word",
    "edit.confirm-go-to-line",
    "edit.contract-selection",
    "edit.copy",
    "edit.cut",
    "edit.decrease-line-indent",
    "edit.delete",
    "edit.delete-horizontal-white-space",
    "edit.duplicate",
    "edit.enable-all-bookmarks",
    "edit.enable-bookmark",
    "edit.expand-selection",
    "edit.expand-selection-to-containing-block",
    "edit.expand-selection-to-line",
    "edit.find-all-references",
    "edit.find-in-files",
    "edit.format-document",
    "edit.format-selection",
    "edit.go-to-all",
    "edit.go-to-base",
    "edit.go-to-brace",
    "edit.go-to-brace-extend",
    "edit.go-to-definition",
    "edit.go-to-file",
    "edit.go-to-implementation",
    "edit.go-to-last-edit-location",
    "edit.go-to-line",
    "edit.go-to-member",
    "edit.go-to-recent-file",
    "edit.go-to-symbol",
    "edit.go-to-text",
    "edit.go-to-type",
    "edit.hide-selection",
    "edit.increase-line-indent",
    "edit.insert-caret",
    "edit.insert-carets-at-all-matching",
    "edit.insert-next-matching-caret",
    "edit.insert-snippet",
    "edit.join-lines",
    "edit.line-cut",
    "edit.line-delete",
    "edit.line-open-above",
    "edit.line-open-below",
    "edit.line-transpose",
    "edit.list-members",
    "edit.make-lowercase",
    "edit.make-uppercase",
    "edit.move-selected-lines-down",
    "edit.move-selected-lines-up",
    "edit.next-bookmark",
    "edit.next-bookmark-in-document",
    "edit.next-bookmark-in-folder",
    "edit.next-issue",
    "edit.next-method",
    "edit.next-subword",
    "edit.parameter-info",
    "edit.peek-definition",
    "edit.preview-quick-action-changes",
    "edit.previous-bookmark",
    "edit.previous-bookmark-in-document",
    "edit.previous-bookmark-in-folder",
    "edit.previous-issue",
    "edit.previous-method",
    "edit.previous-subword",
    "edit.quick-actions",
    "edit.quick-find",
    "edit.quick-info",
    "edit.quick-replace",
    "edit.redo-list",
    "edit.remove-and-sort-usings",
    "edit.remove-last-caret",
    "edit.replace-in-files",
    "edit.rotate-primary-caret-down",
    "edit.rotate-primary-caret-up",
    "edit.select-all",
    "edit.select-previewed-change",
    "edit.select-quick-action",
    "edit.set-line-to-go-to",
    "edit.set-new-name",
    "edit.set-rename-options",
    "edit.skip-next-matching-caret",
    "edit.sort-lines",
    "edit.sort-usings",
    "edit.start-automatic-outlining",
    "edit.stop-hiding-current",
    "edit.stop-outlining",
    "edit.surround-with",
    "edit.swap-anchor",
    "edit.tabify-selected-lines",
    "edit.toggle-all-outlining",
    "edit.toggle-block-comment",
    "edit.toggle-bookmark",
    "edit.toggle-completion-mode",
    "edit.toggle-line-comment",
    "edit.toggle-outlining-expansion",
    "edit.toggle-overwrite-mode",
    "edit.toggle-previewed-change",
    "edit.toggle-rename-options",
    "edit.track-value-source",
    "edit.uncomment-selection",
    "edit.undo-list",
    "edit.untabify-selected-lines",
    "edit.view-call-hierarchy",
    "edit.view-white-space",
    "edit.word-transpose",
    "edit.word-wrap",
    "editor.caret-document-end",
    "editor.caret-document-start",
    "editor.caret-down",
    "editor.caret-left",
    "editor.caret-line-end",
    "editor.caret-line-start",
    "editor.caret-page-down",
    "editor.caret-page-up",
    "editor.caret-right",
    "editor.caret-up",
    "editor.caret-view-bottom",
    "editor.caret-view-top",
    "editor.caret-word-left",
    "editor.caret-word-right",
    "editor.choose-inheritance-target",
    "editor.clear-selection",
    "editor.column-extend-down",
    "editor.column-extend-left",
    "editor.column-extend-line-end",
    "editor.column-extend-line-start",
    "editor.column-extend-right",
    "editor.column-extend-up",
    "editor.column-extend-word-left",
    "editor.column-extend-word-right",
    "editor.create-unit-tests",
    "editor.delete-backward",
    "editor.delete-word-backward",
    "editor.delete-word-forward",
    "editor.focus-navigation-bar",
    "editor.indent",
    "editor.insert-text",
    "editor.move-selection",
    "editor.navigation-bar.choose",
    "editor.navigation-bar.close",
    "editor.navigation-bar.leave",
    "editor.navigation-bar.next-box",
    "editor.navigation-bar.open",
    "editor.navigation-bar.previous-box",
    "editor.navigation-bar.scroll",
    "editor.navigation-bar.select-next",
    "editor.navigation-bar.select-previous",
    "editor.new-line",
    "editor.open-inheritance-menu",
    "editor.outdent",
    "editor.peek-close",
    "editor.peek-copy-full-path",
    "editor.peek-next",
    "editor.peek-previous",
    "editor.peek-promote",
    "editor.peek-save",
    "editor.peek-set-height",
    "editor.peek-show",
    "editor.peek-switch-focus",
    "editor.scroll-line-down",
    "editor.scroll-line-up",
    "editor.select-column-rectangle",
    "editor.select-document-end",
    "editor.select-document-start",
    "editor.select-down",
    "editor.select-left",
    "editor.select-line-end",
    "editor.select-line-start",
    "editor.select-page-down",
    "editor.select-page-up",
    "editor.select-right",
    "editor.select-up",
    "editor.select-view-bottom",
    "editor.select-view-top",
    "editor.select-word-left",
    "editor.select-word-right",
    "editor.set-primary-selection",
    "editor.set-selection",
    "editor.set-zoom",
    "editor.show-in-test-explorer",
    "editor.toggle-outlining-at-line",
    "editor.toggle-sticky-scroll",
    "editor.zoom-100",
    "editor.zoom-150",
    "editor.zoom-20",
    "editor.zoom-200",
    "editor.zoom-400",
    "editor.zoom-50",
    "editor.zoom-70",
    "error-list.clear-all-filters",
    "error-list.clear-search",
    "error-list.copy",
    "error-list.copy-row",
    "error-list.group-by",
    "error-list.move-column",
    "error-list.next-entry",
    "error-list.next-location",
    "error-list.open-entry",
    "error-list.previous-entry",
    "error-list.previous-location",
    "error-list.search",
    "error-list.select-all",
    "error-list.select-entry",
    "error-list.select-source",
    "error-list.set-column-filter",
    "error-list.set-column-width",
    "error-list.set-scope",
    "error-list.sort",
    "error-list.toggle-errors",
    "error-list.toggle-group",
    "error-list.toggle-messages",
    "error-list.toggle-warnings",
    "exception-settings.add",
    "exception-settings.continue-when-unhandled",
    "exception-settings.delete",
    "exception-settings.edit-conditions",
    "exception-settings.move-column",
    "exception-settings.search",
    "exception-settings.select-row",
    "exception-settings.set-column-width",
    "exception-settings.show-only-enabled",
    "exception-settings.toggle-column",
    "exception-settings.toggle-group",
    "exception-window.close",
    "exception-window.set-size",
    "exception-window.show",
    "exception-window.toggle-module",
    "exception-window.toggle-pin",
    "file.close",
    "file.close-new-project-list",
    "file.new-project-list",
    "file.open-file",
    "file.page-setup",
    "file.save",
    "file.save-all",
    "file.start-window",
    "find-in-files.clear-all-filters",
    "find-in-files.copy",
    "find-in-files.filter-column",
    "find-in-files.filter-results",
    "find-in-files.find-all",
    "find-in-files.find-next",
    "find-in-files.find-previous",
    "find-in-files.go-to-result",
    "find-in-files.group-by",
    "find-in-files.keep-results",
    "find-in-files.list-view",
    "find-in-files.lock-column-widths",
    "find-in-files.modify-find",
    "find-in-files.move-column",
    "find-in-files.next-result",
    "find-in-files.previous-result",
    "find-in-files.refresh",
    "find-in-files.replace-next",
    "find-in-files.search-results",
    "find-in-files.set-column-width",
    "find-in-files.show-results",
    "find-in-files.skip-file",
    "find-in-files.sort-results",
    "find-in-files.stop",
    "find-in-files.toggle-column",
    "find-in-files.toggle-grouping",
    "git.annotate-version",
    "git.cancel-branch-dialog",
    "git.cancel-edit-commit-message",
    "git.cancel-identity",
    "git.cancel-new-tag",
    "git.cancel-squash-commits",
    "git.choose-commit-file",
    "git.choose-compared-file",
    "git.clear-toggled-branches",
    "git.close-branch-picker",
    "git.close-commit-details",
    "git.close-message",
    "git.close-remotes-dialog",
    "git.close-repository-picker",
    "git.collapse-all-changes",
    "git.commit-files",
    "git.commit-or-stash",
    "git.compare-branches",
    "git.compare-commits",
    "git.compare-conflict",
    "git.compare-newest-commits",
    "git.compare-with-current-branch",
    "git.compare-with-previous",
    "git.compare-with-unmodified",
    "git.copy-commit-details",
    "git.copy-commit-id",
    "git.edit-commit-message",
    "git.expand-all-changes",
    "git.fetch",
    "git.go-to-child",
    "git.go-to-parent",
    "git.manage-branches",
    "git.open-changed-file",
    "git.open-commit-details-in-new-tab",
    "git.open-identity-dialog",
    "git.peek-difference",
    "git.pin-branch",
    "git.refresh",
    "git.rename-branch",
    "git.restore-deleted-branch",
    "git.restore-dropped-stash",
    "git.select-branch",
    "git.select-branch-dialog-tab",
    "git.select-branch-tab",
    "git.select-change",
    "git.select-commit",
    "git.set-branch-dialog-base",
    "git.set-branch-dialog-filter",
    "git.set-branch-dialog-name",
    "git.set-branch-filter",
    "git.set-changes-filter",
    "git.set-compared-filter",
    "git.set-compared-way",
    "git.set-commit-message",
    "git.set-history-filter",
    "git.set-identity-email",
    "git.set-identity-name",
    "git.set-identity-scope",
    "git.set-new-tag-message",
    "git.set-new-tag-name",
    "git.set-squash-message",
    "git.show-branch-picker",
    "git.show-commit-details",
    "git.show-compared-commit",
    "git.show-local-repositories",
    "git.show-new-tag-dialog",
    "git.show-repository-picker",
    "git.show-squash-commits-dialog",
    "git.sort-compared-files",
    "git.stage",
    "git.stage-all",
    "git.stage-difference",
    "git.stage-rename",
    "git.stash-all",
    "git.stash-all-keep-staged",
    "git.switch-compared-branches",
    "git.switch-repository",
    "git.toggle-annotate",
    "git.toggle-branch-dialog-base-list",
    "git.toggle-branch-dialog-checkout",
    "git.toggle-branch-dialog-track",
    "git.toggle-branch-folder",
    "git.toggle-branch-in-history",
    "git.toggle-branches-pane",
    "git.toggle-changes-filter",
    "git.toggle-changes-list-view",
    "git.toggle-changes-node",
    "git.toggle-changes-section",
    "git.toggle-commit-details-full-height",
    "git.toggle-commit-folder",
    "git.toggle-commit-selection",
    "git.toggle-compared-filter",
    "git.toggle-compared-folder",
    "git.toggle-first-parent",
    "git.toggle-history-band",
    "git.toggle-local-branch-labels",
    "git.toggle-open-as-default-action",
    "git.toggle-open-commit-file-as-default-action",
    "git.toggle-remote-branch-labels",
    "git.toggle-tag-labels",
    "git.toggle-toolbar-action",
    "git.toggle-unsynced-only",
    "git.unstage",
    "git.unstage-all",
    "git.unstage-difference",
    "git.view-commit-details",
    "git.view-file-history",
    "git.view-stash-changes",
    "go-to-all.close",
    "go-to-all.go",
    "go-to-all.select-next",
    "go-to-all.select-previous",
    "go-to-all.select-row",
    "go-to-all.set-filter",
    "go-to-all.set-scope",
    "go-to-all.set-text",
    "go-to-all.toggle-option",
    "go-to-all.toggle-preview",
    "help.show-agent-risks",
    "memory-profiler.move-comparison-column",
    "memory-profiler.move-dominator-column",
    "memory-profiler.move-generation-column",
    "memory-profiler.move-holder-column",
    "memory-profiler.move-merged-path-column",
    "memory-profiler.move-object-column",
    "memory-profiler.move-path-column",
    "memory-profiler.move-program-column",
    "memory-profiler.move-reference-column",
    "memory-profiler.move-similar-retention-column",
    "memory-profiler.move-splitter",
    "memory-profiler.move-type-column",
    "memory-profiler.refresh-programs",
    "memory-profiler.set-comparison-column-width",
    "memory-profiler.set-dominator-column-width",
    "memory-profiler.set-generation-column-width",
    "memory-profiler.set-holder-column-width",
    "memory-profiler.set-merged-path-column-width",
    "memory-profiler.set-object-column-width",
    "memory-profiler.set-path-column-width",
    "memory-profiler.set-program-column-width",
    "memory-profiler.set-reference-column-width",
    "memory-profiler.set-similar-retention-column-width",
    "memory-profiler.set-type-column-width",
    "memory-profiler.toggle-comparison-column",
    "memory-profiler.toggle-dominator-column",
    "memory-profiler.toggle-generation-column",
    "memory-profiler.toggle-holder-column",
    "memory-profiler.toggle-merged-path-column",
    "memory-profiler.toggle-object-column",
    "memory-profiler.toggle-path-column",
    "memory-profiler.toggle-program-column",
    "memory-profiler.toggle-reference-column",
    "memory-profiler.toggle-similar-retention-column",
    "memory-profiler.toggle-type-column",
    "new-project.cancel",
    "new-project.list-kinds",
    "output.copy",
    "output.go-to-message",
    "output.next-message",
    "output.previous-message",
    "output.select-all",
    "output.select-source",
    "output.toggle-word-wrap",
    "packages.cancel-change",
    "packages.cancel-restore",
    "packages.focus-search",
    "packages.hide-license-note",
    "packages.manage",
    "packages.move-splitter",
    "packages.show-details",
    "packages.show-rows",
    "packages.toggle-group",
    "packages.toggle-options",
    "packages.toggle-preview",
    "parameter-info.close",
    "parameter-info.next-overload",
    "parameter-info.previous-overload",
    "quick-find.close",
    "quick-find.find-all",
    "quick-find.find-next",
    "quick-find.find-next-selected",
    "project-properties.browse",
    "project-properties.open",
    "project-properties.open-project-file",
    "project-properties.search",
    "project-properties.show-section",
    "project-properties.vary",
    "quick-find.find-previous",
    "quick-find.find-previous-selected",
    "quick-find.replace-all",
    "quick-find.replace-next",
    "recovery.move-column",
    "recovery.set-column-width",
    "solution-explorer.add-class",
    "solution-explorer.add-editor-config",
    "solution-explorer.add-existing-item",
    "solution-explorer.add-existing-item-as-link",
    "solution-explorer.add-project-reference",
    "solution-explorer.add-solution-folder",
    "solution-explorer.back",
    "solution-explorer.cancel-new-item",
    "solution-explorer.cancel-references",
    "solution-explorer.clear-search",
    "solution-explorer.close-search-options",
    "solution-explorer.collapse-all",
    "solution-explorer.collapse-all-descendants",
    "solution-explorer.collapse-node",
    "solution-explorer.configure-startup-projects",
    "solution-explorer.copy",
    "solution-explorer.copy-full-path",
    "solution-explorer.edit-project-file",
    "solution-explorer.expand-all-descendants",
    "solution-explorer.expand-node",
    "solution-explorer.file-nesting",
    "solution-explorer.forward",
    "solution-explorer.hide-folder",
    "solution-explorer.hide-unloaded-projects",
    "solution-explorer.home",
    "solution-explorer.manage-packages",
    "solution-explorer.manage-packages-for-solution",
    "solution-explorer.move-reference-column",
    "solution-explorer.navigate-to-project",
    "solution-explorer.new-view",
    "solution-explorer.open",
    "solution-explorer.overview",
    "solution-explorer.pending-changes-filter",
    "solution-explorer.preview-selected-items",
    "solution-explorer.project-build-order",
    "solution-explorer.project-dependencies",
    "solution-explorer.properties",
    "solution-explorer.scope-to-this",
    "solution-explorer.search",
    "solution-explorer.search-for",
    "solution-explorer.search-references",
    "solution-explorer.search-options",
    "solution-explorer.search-within-external-items",
    "solution-explorer.search-within-file-contents",
    "solution-explorer.select-node",
    "solution-explorer.select-reference",
    "solution-explorer.set-as-startup-project",
    "solution-explorer.set-new-item-name",
    "solution-explorer.set-reference-column-width",
    "solution-explorer.show-all-files",
    "solution-explorer.show-all-templates",
    "solution-explorer.show-in-test-explorer",
    "solution-explorer.stop-file-operation",
    "solution-explorer.switch-views",
    "solution-explorer.sync-with-active-document",
    "solution-explorer.task-runner-explorer",
    "solution-explorer.toggle-reference",
    "solution-explorer.unhide-folders",
    "solution-explorer.view-in-object-browser",
    "symbol-results.clear-all-filters",
    "symbol-results.copy",
    "symbol-results.group-by",
    "symbol-results.group-by-other-parts",
    "symbol-results.keep-results",
    "symbol-results.list-view",
    "symbol-results.lock-column-widths",
    "symbol-results.move-column",
    "symbol-results.next-location",
    "symbol-results.open",
    "symbol-results.previous-location",
    "symbol-results.scope",
    "symbol-results.search",
    "symbol-results.select",
    "symbol-results.set-column-width",
    "symbol-results.show-window",
    "symbol-results.stop-search",
    "symbol-results.toggle-column",
    "symbol-results.toggle-group",
    "task-list.clear-all-filters",
    "task-list.copy",
    "task-list.group-by",
    "task-list.lock-column-widths",
    "task-list.move-column",
    "task-list.open-entry",
    "task-list.search",
    "task-list.select-entry",
    "task-list.set-column-width",
    "task-list.set-scope",
    "task-list.show-project-rank",
    "task-list.sort",
    "task-list.toggle-column",
    "task-list.toggle-group",
    "test.cancel",
    "test.clear-all-filters",
    "test.filter-by-state",
    "test.sort",
    "test.clear-all-results",
    "test.clear-all-results-in-view",
    "test.clear-results",
    "test.close-menu",
    "test.collapse",
    "test.collapse-all",
    "test.expand",
    "test.expand-all",
    "test.go-to-stack-entry",
    "test.move-column",
    "test.move-details-border",
    "test.go-to-test",
    "test.group-by",
    "test.open-context-menu",
    "test.open-options-menu",
    "test.open-playlist-menu",
    "test.open-run-menu",
    "test.search",
    "test.select",
    "test.set-column-width",
    "test.show-output",
    "test.copy-details",
    "test.select-all-details",
    "test.toggle-wrap-text",
    "tools.create-guid",
    "tools.error-lookup",
    "variables.move-column",
    "variables.search-depth",
    "variables.set-column-width",
    "variables.show-only-pinned",
    "variables.show-pinned-names",
    "variables.toggle-hexadecimal",
    "view.all-windows",
    "view.autos",
    "view.bookmark-window",
    "view.breakpoints",
    "view.call-hierarchy",
    "view.call-stack",
    "view.choose-from-navigation-history",
    "view.class-view",
    "view.close-navigation-history-list",
    "view.code-coverage",
    "view.code-definition-window",
    "view.containers",
    "view.diagnostic-analysis",
    "view.diagnostic-tools",
    "view.disassembly",
    "view.error-list",
    "view.exception-settings",
    "view.full-screen",
    "view.git-changes",
    "view.git-repository",
    "view.immediate",
    "view.locals",
    "view.modules",
    "view.navigate-backward",
    "view.navigate-forward",
    "view.navigation-history-list",
    "view.next-task",
    "view.notifications",
    "view.object-browser",
    "view.open",
    "view.output",
    "view.parallel-stacks",
    "view.previous-task",
    "view.processes",
    "view.properties-window",
    "view.property-pages",
    "view.registers",
    "view.server-explorer",
    "view.solution-explorer",
    "view.task-list",
    "view.tasks",
    "view.test-explorer",
    "view.threads",
    "view.toolbar-debug",
    "view.toolbar-standard",
    "view.toolbar-text-editor",
    "view.toolbox",
    "view.watch-1",
    "view.watch-2",
    "view.watch-3",
    "view.watch-4",
    "view.zoom-in",
    "view.zoom-out",
    "window.activate-document",
    "window.auto-hide",
    "window.auto-hide-all",
    "window.choose-from-tab-list",
    "window.close-all-tabs",
    "window.close-document",
    "window.close-document-tabs",
    "window.close-tab-list",
    "window.close-tool-window",
    "window.dismiss-tab-overflow-hint",
    "window.dock",
    "window.dock-as-tabbed-document",
    "window.dock-tool-window",
    "window.float",
    "window.float-document",
    "window.go-to-active-document",
    "window.keep-tab-open",
    "window.manage-window-layouts",
    "window.move-comparison-divider",
    "window.move-split",
    "window.move-tab",
    "window.new-window",
    "window.next-difference",
    "window.next-document",
    "window.next-split-pane",
    "window.pin-tab",
    "window.place-floating-tool-window",
    "window.position-menu",
    "window.previous-difference",
    "window.previous-document",
    "window.previous-split-pane",
    "window.remove-split",
    "window.reset-window-layout",
    "window.resize-pane",
    "window.resize-slid-out-window",
    "window.restore-closed-tab",
    "window.return-to-main-window",
    "window.save-window-layout",
    "window.search",
    "window.set-tab-layout",
    "window.show-sidebar-tabs",
    "window.show-tool-window",
    "window.slide-in",
    "window.split-editor",
    "window.tab-list",
    "window.tab-well-options",
    "window.undock-to-window",
    "window.windows",
];

/// The commands agents may run only with a permission, with the permissions each is registered with.
const DANGEROUS: &[(&str, &[PermissionNeed])] = &[
    ("breakpoints.delete-shown", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("breakpoints.disable-shown", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("breakpoints.enable-shown", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.build-project", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.build-solution", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.clean-project", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.clean-solution", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.manager-choose-solution-configuration", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("build.manager-choose-solution-platform", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("build.pack", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.publish", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&PUSH)]),
    ("build.rebuild-project", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.rebuild-solution", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.run-code-analysis", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("build.set-configuration", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("build.set-platform", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("call-stack.copy", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("containers.attach-to-process", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.open-terminal", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.prune", &[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]),
    ("containers.prune-images", &[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]),
    ("containers.pull-image", &[PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.remove", &[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]),
    ("containers.remove-image", &[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]),
    ("containers.run-image", &[PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.run-image-interactive", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.start", &[PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.stop", &[PermissionNeed::Always(&RUN_CONTAINERS)]),
    ("containers.tag-image", &[PermissionNeed::Always(&REMOVE_CONTAINERS_AND_IMAGES)]),
    ("debug.attach-to-process", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.break-all", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.choose-breakpoint-condition", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.continue", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.debug-installed-app-package", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.delete-all-breakpoints", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.copy-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.delete-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&DELETE_FILES)]),
    ("debug.detach-all", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.disable-all-breakpoints", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.enable-all-breakpoints", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.evaluate-immediate", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.hot-reload", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.move-launch-project", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.new-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.open-linked-browsers-dashboard", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.performance-profiler", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.quick-watch", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.reattach-to-process", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.refresh-linked-browsers", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.relaunch-performance-profiler", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.rename-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.restart", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.select-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.set-breakpoint-action", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.set-breakpoint-conditions", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.set-launch-action", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.set-next-statement", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.set-startup-choice", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.share-launch-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.show-value", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.start", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.start-without-debugging", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.step-into", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.step-out", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.step-over", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.stop-debugging", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("debug.terminate-all", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("diagnostic-tools.record-cpu-profile", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("diagnostic-tools.take-snapshot", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("edit.open-diagnostic-help", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("edit.open-quick-action-help", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("edit.paste", &[PermissionNeed::Always(&READ_THE_CLIPBOARD)]),
    ("edit.show-clipboard-history", &[PermissionNeed::Always(&READ_THE_CLIPBOARD)]),
    ("editor.add-watch", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("editor.debug-tests", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("editor.execute-in-interactive", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("editor.force-run-to-cursor", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("editor.run-tests", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("editor.run-to-cursor", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("error-list.show-help", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("exception-window.copy-details", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("exception-window.show-part", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("exception-window.toggle-break-when-thrown", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("exception-window.toggle-settings", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("exception-window.view-details", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("file.add-existing-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.add-new-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.close-solution", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.exit", &[PermissionNeed::Always(&EXIT_RUSTIDE)]),
    ("file.new-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.open-folder", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.open-project-solution", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.open-recent-solution", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.open-web-site", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("file.open-workspace", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("git.abort-operation", &[PermissionNeed::Always(&COMMIT)]),
    ("git.amend-commit-message", &[PermissionNeed::Always(&COMMIT)]),
    ("git.apply-stash", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.cancel-operation", &[PermissionNeed::Always(&COMMIT)]),
    ("git.checkout-commit", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.cherry-pick-commit", &[PermissionNeed::Always(&COMMIT)]),
    ("git.commit-all", &[PermissionNeed::Always(&COMMIT)]),
    ("git.commit-and-push", &[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)]),
    ("git.commit-and-sync", &[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)]),
    ("git.commit-staged", &[PermissionNeed::Always(&COMMIT)]),
    ("git.confirm-identity", &[PermissionNeed::Always(&COMMIT)]),
    ("git.confirm-new-tag", &[PermissionNeed::Always(&COMMIT)]),
    ("git.confirm-squash-commits", &[PermissionNeed::Always(&COMMIT)]),
    ("git.continue-operation", &[PermissionNeed::Always(&COMMIT)]),
    ("git.delete-changed-file", &[PermissionNeed::Always(&DELETE_FILES)]),
    ("git.delete-tag", &[PermissionNeed::Always(&COMMIT)]),
    ("git.drop-all-stashes", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.drop-stash", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.force-push", &[PermissionNeed::Always(&PUSH)]),
    ("git.merge-branch", &[PermissionNeed::Always(&COMMIT)]),
    ("git.new-tag", &[PermissionNeed::Always(&COMMIT)]),
    ("git.open-in-browser", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("git.open-in-file-manager", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("git.open-in-terminal", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("git.pop-stash", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.pull", &[PermissionNeed::Always(&COMMIT)]),
    ("git.push", &[PermissionNeed::Always(&PUSH)]),
    ("git.push-tag", &[PermissionNeed::Always(&PUSH)]),
    ("git.push-tags", &[PermissionNeed::Always(&PUSH)]),
    ("git.rebase-onto-branch", &[PermissionNeed::Always(&COMMIT)]),
    ("git.reset-branch", &[PermissionNeed::Always(&COMMIT)]),
    ("git.revert-commit", &[PermissionNeed::Always(&COMMIT)]),
    ("git.set-identity", &[PermissionNeed::Always(&COMMIT)]),
    ("git.skip-commit", &[PermissionNeed::Always(&COMMIT)]),
    ("git.squash-commits", &[PermissionNeed::Always(&COMMIT)]),
    ("git.sync", &[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)]),
    ("git.toggle-amend", &[PermissionNeed::Always(&COMMIT)]),
    ("git.undo-branch-change", &[PermissionNeed::Always(&COMMIT)]),
    ("git.undo-changes", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.undo-difference", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("git.unset-upstream-branch", &[PermissionNeed::Always(&COMMIT)]),
    ("memory-profiler.attach", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("memory-profiler.back", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.begin-rename", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.cancel-rename", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.cancel-snapshot", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("memory-profiler.choose-snapshot", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.clear-comparison", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.close-menu", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.compare", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("immediate.cancel-evaluation", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("immediate.clear", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("immediate.copy", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("immediate.select-all", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.delete-snapshot", &[PermissionNeed::Always(&DELETE_FILES)]),
    ("memory-profiler.detach", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("memory-profiler.filter", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.filter-kind", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.filter-solution-types", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.filter-value-types", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.forward", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.go-to-source", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.group-by-assembly", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.group-by-interface", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.group-types", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.leave-middle", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.move-view-splitter", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.next-path", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.only-this-path", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-bindings", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-block", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-dominators", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-equal-strings", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-event-handlers", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-generation", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-grouping-menu", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-kinds-menu", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-nearly-empty-arrays", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-object", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-pinned-objects", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-retained", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-snapshot", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-similar", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-type", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.open-waiting-for-finalizer", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.previous-path", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.rename-snapshot", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.select-row", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.select-snapshot", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.set-middle", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-bars", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-comparison", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-dominators", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-generations", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-left-out", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-merged-paths", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-objects", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-overview", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-paths", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-referred-to-by", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-refers-to", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-rings", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-similar-retention", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-types", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.show-what-holds-it", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.sort", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("memory-profiler.take-snapshot", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("memory-profiler.toggle-row", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("output.clear", &[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]),
    ("packages.check-all-updates", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.check-update", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.choose-source", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.choose-version", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.include-prerelease", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.install", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.load-more", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.open-link", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("packages.refresh", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.restore", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("packages.search", &[PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.show-page", &[PermissionNeed::ForArgument { permission: &ASK_PACKAGE_SOURCES, parameter: "page", values: &["browse"] }]),
    ("packages.uninstall", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.update", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("packages.update-checked", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&ASK_PACKAGE_SOURCES)]),
    ("project-properties.show-documentation", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("quick-watch.add-watch", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("quick-watch.close", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("quick-watch.evaluate", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("quick-watch.set-expression", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.add-existing-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.add-new-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.batch-build", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.build", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.build-docker-image", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.clean", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.clean-solution", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.debug-tests", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.delete", &[PermissionNeed::Always(&DELETE_FILES)]),
    ("solution-explorer.load-direct-dependencies", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.load-entire-dependency-tree", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.open-in-terminal", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.pack", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.paste", &[PermissionNeed::Always(&READ_THE_CLIPBOARD)]),
    ("solution-explorer.publish", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&PUSH)]),
    ("solution-explorer.rebuild", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.rebuild-solution", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.reload-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.remove", &[PermissionNeed::Always(&DELETE_FILES)]),
    ("solution-explorer.run-tests", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.unload-project", &[PermissionNeed::Always(&OPEN_SOLUTIONS)]),
    ("solution-explorer.update-packages", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("solution-explorer.view-in-browser", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.debug", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.debug-all", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.debug-all-in-view", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.debug-last-run", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.repeat-last-run", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-all", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-all-in-view", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-failed", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-not-run", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-passed", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("test.run-until-failure", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.add-watch", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.break-when-value-changes", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.collapse-parent", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.copy", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.copy-value", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.edit-value", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.go-to-source", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.insert-conditional-breakpoint", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.insert-tracepoint", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.pin-member", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.search", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.search-next", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.search-previous", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("variables.select-all", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.select-row", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("variables.toggle-row", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("view.terminal", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.add", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.add-text", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.apply-edit", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.cancel-edit", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("watch.change", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.edit", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.evaluate", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
    ("watch.move", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("watch.paste", &[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&READ_THE_CLIPBOARD)]),
    ("watch.clear", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("watch.remove", &[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]),
    ("window.open-question-link", &[PermissionNeed::Always(&RUN_PROGRAMS)]),
];

/// The commands whose danger depends on the state Rustide is in. What they need each time is decided in [`QUESTIONS`].
const DEPENDS_ON_STATE: &[&str] = &[
    // An expression or a message of the breakpoint runs code of the program (BREAKPOINT-088).
    "breakpoints.import",
    "breakpoints.set-enabled",
    "breakpoints.switch-selected",
    "debug.close-breakpoint-settings",
    "debug.enable-breakpoint",
    "debug.set-breakpoint-dependency",
    "debug.set-breakpoint-once-hit",
    "debug.switch-breakpoint",
    // Another active configuration or platform has the solution loaded again (BUILDCONFIG-062).
    "build.create-configuration",
    "build.create-platform",
    "build.edit-apply-rename",
    "build.new-configuration-confirm",
    "build.new-platform-confirm",
    "build.rename-configuration",
    "build.rename-platform",
    "build.edit-remove",
    "build.remove-configuration",
    "build.remove-platform",
    "edit.redo",
    "edit.redo-last-global-action",
    "edit.redo-steps",
    // Only a file that is not open needs Change Closed Files, which is known once the language service has answered (RENAME-034).
    "edit.apply-rename",
    "edit.rename",
    "edit.undo",
    "edit.undo-last-global-action",
    "edit.undo-steps",
    // Writing over a file that is there needs Delete Files, which is only known once somebody looks at the disk (FILECMD-052).
    "file.save-as",
    "find-in-files.replace-all",
    "git.checkout-branch",
    "git.delete-branch",
    "git.ignore-and-untrack",
    "git.ignore-extension",
    "git.ignore-file",
    "git.keep-current",
    "git.new-branch",
    "git.take-incoming",
    // Only on the page Installed the package is known on this computer (NUGET-071).
    "packages.select-package",
    // The commands that a build runs are properties too (PROJPROP-050).
    "project-properties.reset",
    "project-properties.set",
    "project-properties.unify",
    // Adding evaluates the project, whose files an agent may have written (MCPOPTIONS-061).
    "solution-explorer.add-new-folder",
    "solution-explorer.add-new-item",
    "solution-explorer.confirm-new-item",
    // Only a launch profile that is in a file and was deleted in the page needs Delete Files (REFS-070).
    "debug.apply-startup-page",
    "debug.confirm-startup-page",
    // Only a reference that was unchecked goes, which needs Delete Files (REFS-051).
    "solution-explorer.confirm-references",
    "window.answer-question",
];

/// The answers of a kind of question with the permissions each needs, or `None` when only the user can answer it.
type DecidedAnswers = Option<&'static [(&'static str, &'static [&'static AgentPermission])]>;

/// Every kind of question a feature can ask, with what its answers need from agents. A new kind fails until it is decided here.
const QUESTIONS: &[(&str, DecidedAnswers)] = &[
    ("breakpoints.delete-shown", None),
    ("build.remove-active-name", Some(&[("remove", &[&DELETE_FILES, &OPEN_SOLUTIONS]), ("cancel", &[])])),
    ("build.remove-name", Some(&[("remove", &[&DELETE_FILES]), ("cancel", &[])])),
    ("containers.prune-containers", Some(&[("remove", &[&REMOVE_CONTAINERS_AND_IMAGES]), ("cancel", &[])])),
    ("containers.prune-images", Some(&[("remove", &[&REMOVE_CONTAINERS_AND_IMAGES]), ("cancel", &[])])),
    ("containers.remove-container", Some(&[("remove", &[&REMOVE_CONTAINERS_AND_IMAGES]), ("cancel", &[])])),
    ("containers.remove-image", Some(&[("remove", &[&REMOVE_CONTAINERS_AND_IMAGES]), ("cancel", &[])])),
    ("debug.delete-all-breakpoints", None),
    ("debug.stop-before-closing", Some(&[("stop", &[&RUN_PROGRAMS, &OPEN_SOLUTIONS]), ("cancel", &[])])),
    ("debug.stop-before-exit", Some(&[("stop", &[&RUN_PROGRAMS, &EXIT_RUSTIDE]), ("cancel", &[])])),
    ("diagnostic-tools.switch-on", Some(&[("yes", &[]), ("no", &[])])),
    ("documents.changed-on-disk", Some(&[("load", &[&DISCARD_UNSAVED_WORK]), ("keep", &[])])),
    ("documents.save-changes", Some(&[("save", &[]), ("dont-save", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    (
        "documents.save-changes-before-closing-solution",
        Some(&[("save", &[&OPEN_SOLUTIONS]), ("dont-save", &[&DISCARD_UNSAVED_WORK, &OPEN_SOLUTIONS]), ("cancel", &[])]),
    ),
    ("documents.save-changes-before-exit", Some(&[("save", &[&EXIT_RUSTIDE]), ("dont-save", &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE]), ("cancel", &[])])),
    ("documents.save-over-changes", Some(&[("save-mine", &[&DELETE_FILES]), ("load", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    (
        "documents.save-over-changes-before-closing-solution",
        Some(&[("save-mine", &[&DELETE_FILES, &OPEN_SOLUTIONS]), ("load", &[&DISCARD_UNSAVED_WORK, &OPEN_SOLUTIONS]), ("cancel", &[])]),
    ),
    (
        "documents.save-over-changes-before-exit",
        Some(&[("save-mine", &[&DELETE_FILES, &EXIT_RUSTIDE]), ("load", &[&DISCARD_UNSAVED_WORK, &EXIT_RUSTIDE]), ("cancel", &[])]),
    ),
    ("edit.take-steps-in-closed-files", Some(&[("all-files", &[&CHANGE_CLOSED_FILES]), ("this-file", &[]), ("cancel", &[])])),
    (
        "edit.take-steps-in-closed-files-with-rename",
        Some(&[("all-files", &[&CHANGE_CLOSED_FILES, &RENAME_AND_MOVE_FILES]), ("this-file", &[]), ("cancel", &[])]),
    ),
    ("edit.take-steps-in-open-files", Some(&[("all-files", &[]), ("this-file", &[]), ("cancel", &[])])),
    ("edit.take-steps-with-rename", Some(&[("all-files", &[&RENAME_AND_MOVE_FILES]), ("this-file", &[]), ("cancel", &[])])),
    ("files.choose-version", None),
    ("git.abort-operation", Some(&[("abort", &[&COMMIT]), ("cancel", &[])])),
    ("git.amend-on-server", Some(&[("amend", &[&COMMIT]), ("cancel", &[])])),
    ("git.checkout-commit", Some(&[("checkout", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.checkout-leaving-commits", Some(&[("new-branch", &[]), ("checkout", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.checkout-with-changes", Some(&[("stash-reapply", &[&DISCARD_UNSAVED_WORK]), ("stash-leave", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.cherry-pick-commit", Some(&[("cherry-pick", &[&COMMIT]), ("cancel", &[])])),
    ("git.delete-branch", Some(&[("delete", &[&COMMIT]), ("cancel", &[])])),
    ("git.delete-remote-branch", Some(&[("delete", &[&PUSH]), ("cancel", &[])])),
    ("git.delete-tag", Some(&[("delete", &[&COMMIT]), ("cancel", &[])])),
    ("git.drop-all-stashes", Some(&[("drop-all", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.drop-stash", Some(&[("drop", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.force-push", Some(&[("force-push", &[&PUSH]), ("cancel", &[])])),
    ("git.merge-branch", Some(&[("merge", &[&COMMIT]), ("cancel", &[])])),
    ("git.push-failed", Some(&[("pull-then-push", &[&COMMIT, &PUSH]), ("pull", &[&COMMIT]), ("force-push", &[&PUSH]), ("cancel", &[])])),
    ("git.rebase-onto-branch", Some(&[("rebase", &[&COMMIT]), ("cancel", &[])])),
    ("git.rebase-with-changes", Some(&[("stash-reapply", &[&COMMIT]), ("stash-leave", &[&COMMIT]), ("cancel", &[])])),
    ("git.remove-remote", None),
    ("git.replace-conflicted-file", Some(&[("replace", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.reset-delete-changes", Some(&[("reset", &[&COMMIT, &DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.reset-keep-changes", Some(&[("reset", &[&COMMIT]), ("cancel", &[])])),
    ("git.revert-commit", Some(&[("revert", &[&COMMIT]), ("cancel", &[])])),
    ("git.save-before-apply-stash", Some(&[("save", &[&DISCARD_UNSAVED_WORK]), ("dont-save", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.save-before-checkout", Some(&[("save", &[&DISCARD_UNSAVED_WORK]), ("dont-save", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.save-before-commit", Some(&[("save", &[&COMMIT]), ("dont-save", &[&COMMIT]), ("cancel", &[])])),
    ("git.save-before-commit-and-push", Some(&[("save", &[&COMMIT, &PUSH]), ("dont-save", &[&COMMIT, &PUSH]), ("cancel", &[])])),
    ("git.save-before-ignore", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-merge", Some(&[("save", &[&COMMIT]), ("dont-save", &[&COMMIT]), ("cancel", &[])])),
    ("git.save-before-operation", Some(&[("save", &[&COMMIT]), ("dont-save", &[&COMMIT]), ("cancel", &[])])),
    ("git.save-before-pop-stash", Some(&[("save", &[&DISCARD_UNSAVED_WORK]), ("dont-save", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("git.save-before-rebase", Some(&[("save", &[&COMMIT]), ("dont-save", &[&COMMIT]), ("cancel", &[])])),
    ("git.save-before-replace", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-staging", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-stash", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-take-side", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-undo", Some(&[("save", &[]), ("dont-save", &[]), ("cancel", &[])])),
    ("git.save-before-undo-branch-change", Some(&[("save", &[&COMMIT]), ("dont-save", &[&COMMIT]), ("cancel", &[])])),
    ("git.squash-commits", Some(&[("squash", &[&COMMIT]), ("cancel", &[])])),
    ("git.stage-with-markers", Some(&[("stage-anyway", &[]), ("cancel", &[])])),
    ("git.undo-changes", Some(&[("undo", &[&DISCARD_UNSAVED_WORK]), ("cancel", &[])])),
    ("documents.lose-contents", Some(&[("close", &[&DELETE_FILES]), ("cancel", &[])])),
    ("documents.lose-contents-before-closing-solution", Some(&[("close", &[&DELETE_FILES, &OPEN_SOLUTIONS]), ("cancel", &[])])),
    ("documents.lose-contents-before-exit", Some(&[("close", &[&DELETE_FILES, &EXIT_RUSTIDE]), ("cancel", &[])])),
    ("mcp.enable-all-permissions", None),
    ("memory-profiler.delete-snapshot", Some(&[("delete", &[&DELETE_FILES]), ("cancel", &[])])),
    ("new-project.save-solution-file", Some(&[("save", &[&OPEN_SOLUTIONS]), ("cancel", &[])])),
    ("packages.accept-licenses", None),
    ("solution-explorer.save-project-file", Some(&[("save", &[]), ("cancel", &[])])),
    ("solutions.remove-missing", Some(&[("remove", &[]), ("keep", &[])])),
    ("variables.value-not-set", Some(&[("edit-again", &[&READ_PROGRAM_OUTPUT, &RUN_PROGRAMS]), ("keep", &[])])),
];

/// The commands that never run for an agent, whatever is turned on (ADR 0006, point 7): those of the options window and of its MCP section, once they exist,
/// what changes a choice that is the user's own (FINDFILES-061), what decides about unsaved work from before a crash (RECOVER-062), and what changes or runs
/// the line that a person types in the Immediate window (IMMEDIATE-020), and what is typed and chosen in the dialog for new projects (NEWPROJ-102), and what
/// asks for the completion list where a person types an expression (VARIABLES-137).
const USER_ONLY: &[&str] = &[
    "debug.options",
    "edit.incremental-search",
    "edit.reverse-incremental-search",
    "file.recover-unsaved-work",
    "find-in-files.choose-folders",
    "find-in-files.set-choice",
    "find-in-files.show-column-filter",
    "git.add-remote",
    "git.edit-remote",
    "git.manage-remotes",
    "git.remove-remote",
    "git.show-settings",
    "immediate.clear-last-line",
    "immediate.complete-word",
    "immediate.cut",
    "immediate.list-members",
    "immediate.next-input",
    "immediate.paste",
    "immediate.previous-input",
    "immediate.run-last-line",
    "immediate.set-last-line",
    "mcp.disable-all-permissions",
    "mcp.enable-all-permissions",
    "mcp.show-options",
    "memory-profiler.work-out-retained-sizes",
    "new-project.back",
    "new-project.choose-location",
    "new-project.choose-options",
    "new-project.clear-filters",
    "new-project.close-dialog",
    "new-project.close-message",
    "new-project.create",
    "new-project.next",
    "new-project.search",
    "new-project.select-kind",
    "new-project.select-used-kind",
    "new-project.set-filter",
    "new-project.set-framework",
    "new-project.set-location",
    "new-project.set-option",
    "new-project.set-project-name",
    "new-project.set-same-directory",
    "new-project.set-solution",
    "new-project.set-solution-name",
    "options.accept",
    "options.cancel",
    "options.collapse-section",
    "options.expand-section",
    "options.search",
    "options.select-page",
    "options.set-value",
    "quick-find.find-in-files",
    "quick-find.replace-in-files",
    "quick-find.set-choice",
    "recovery.close",
    "recovery.decline",
    "recovery.recover",
    "recovery.select-copy",
    "recovery.toggle-copy",
    "recovery.toggle-solution",
    "solution-explorer.compare-with",
    "test.options",
    "tools.options",
    "tools.show-in-application-menu",
    "watch.complete-word",
    "watch.list-members",
];

/// The commands that do nothing yet and whose danger cannot be decided before their spec says what they will do, with what makes it doubtful. Until then they
/// are for the user only (MCPOPTIONS-064). A command leaves this list at the latest when it is implemented.
const UNDECIDED: &[(&str, &str)] = &[
    ("breakpoints.enable-group-after-breakpoint", "what a group waits for belongs to the settings of a breakpoint (BREAKPOINT-067)"),
    ("debug.clear-all-data-tips", "it removes the values the user pinned in the editor, and whether they can be brought back is open"),
    ("debug.debug-dump-file", "it reads a file from anywhere, and what debugging a dump starts is out of the scope of DEBUGRUN"),
    ("debug.debug-properties", "it opens what decides which program is started later, and no spec says what that is"),
    ("debug.export-data-tips", "it writes a file and can replace another one"),
    ("debug.import-data-tips", "it reads a file from anywhere"),
    ("debug.new-data-breakpoint", "what it stops at is a value of the running program, and no spec says how it is given"),
    ("debug.new-function-breakpoint", "its dialog takes a condition and a message, which run code (BREAKPOINT-052)"),
    ("debug.set-breakpoint-filter", "no spec says yet how the threads and processes are named (BREAKPOINT-032)"),
    ("debug.save-dump-as", "it writes the memory of the program to a file and can replace another one"),
    ("edit.clear-all-bookmarks-in-document", "it removes bookmarks, and whether Undo brings them back is open"),
    ("edit.clear-bookmarks", "it removes bookmarks, and whether Undo brings them back is open"),
    ("edit.encapsulate-field", "it can change closed files"),
    ("edit.extract-interface", "it writes a new file and can change closed ones"),
    ("edit.insert-file-as-text", "it reads any file"),
    ("edit.remove-parameters", "it can change closed files"),
    ("edit.reorder-parameters", "it can change closed files"),
    ("editor.peek-open-containing-folder", "starts another program"),
    ("file.account-settings", "what accounts Rustide will have is open"),
    ("file.clone-repository", "contacts a server and writes many files; it also needs Open Solutions if it opens what it cloned"),
    ("file.print", "paper cannot be taken back"),
    ("git.create-repository", "it writes Git data into the solution's folder, and GITMENU-004 leaves its dialog to a spec of its own"),
    ("solution-explorer.add-com-reference", "changes a project file"),
    ("solution-explorer.add-existing-web-site", "it loads a project, which runs what its files say, so it may need Open Solutions"),
    ("solution-explorer.add-service-reference", "it contacts a server and changes a project file"),
    ("solution-explorer.add-shared-project-reference", "changes a project file"),
    ("solution-explorer.browse-with", "it can start a program"),
    ("solution-explorer.configure-external-tools", "it decides which programs run later"),
    ("solution-explorer.cut", "moves files together with Paste"),
    ("solution-explorer.exclude-from-project", "changes a project file"),
    ("solution-explorer.manage-client-side-libraries", "it can download files"),
    ("solution-explorer.manage-user-secrets", "it opens the secrets of the user"),
    ("solution-explorer.open-containing-folder", "starts another program"),
    ("solution-explorer.open-folder-in-file-explorer", "starts another program"),
    ("solution-explorer.open-with", "it can start another program"),
    ("solution-explorer.remove-unused-references", "changes a project file"),
    ("solution-explorer.rename", "renames files"),
    ("solution-explorer.save-as-solution-filter", "it can replace another file"),
    ("solution-explorer.sync-namespaces", "changes many files at once"),
    ("test.add-to-playlist", "TESTEXP-113 leaves it open until stage 4"),
    ("test.open-playlist-file", "TESTEXP-113 leaves it open until stage 4"),
    ("test.open-test-log", "TESTEXP-113 leaves it open until stage 4"),
    ("test.select-run-settings-file", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.set-processor-architecture-arm64", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.set-processor-architecture-auto", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.set-processor-architecture-x64", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.set-processor-architecture-x86", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.toggle-auto-detect-run-settings", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.toggle-play-sound", "TESTEXP-113 leaves it open until stage 4"),
    ("test.toggle-run-after-build", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("test.toggle-run-in-parallel", "it decides what later runs do, and TESTEXP-113 leaves it open until stage 4"),
    ("tools.choose-toolbox-items", "it can load components from other programs' files"),
    ("tools.code-snippets-manager", "it can add and remove files"),
    ("tools.connect-to-database", "it contacts a server"),
    ("tools.connect-to-server", "it contacts a server"),
    ("tools.customize", "it can change the menus and shortcuts of the user"),
    ("tools.external-tools", "it decides which programs run later"),
    ("tools.get-tools-and-features", "it can install programs"),
    ("tools.import-and-export-settings", "it can replace all settings of the user"),
    ("tools.manage-preview-features", "it can switch on what is not finished"),
    ("view.open-with", "it can start another program"),
];

/// Sets up the workbench as both apps do and returns what `read` returns.
///
/// # Errors
///
/// Returns why the workbench could not be created.
fn with_workbench<T>(read: impl FnOnce(&mut App) -> T) -> Result<T, String> {
    let options = HostLaunchOptions::new("this-program-does-not-exist-anywhere".into(), "Rustide.Host.dll".into());
    let context = TestAppContext::single();
    context.update(|app| {
        let _workbench = Workbench::create_with_git(app, options, git_that_reads_nothing()).map_err(|error| error.to_string())?;
        Ok(read(app))
    })
}

/// Returns what is wrong with how `command` is registered, compared with the lists above, or `None` when it is as decided.
fn difference(command: &Command) -> Option<String> {
    let id = command.id.as_str();
    let access = command.agent_access;
    if let Some((_, decided)) = DANGEROUS.iter().find(|(dangerous, _)| *dangerous == id) {
        return (access != AgentAccess::NeedsPermissions(decided)).then(|| format!("{id} is registered as {access:?}, but needs {decided:?}"));
    }
    if DEPENDS_ON_STATE.contains(&id) {
        return (!matches!(access, AgentAccess::DependsOnState { .. })).then(|| format!("{id} is registered as {access:?}, but depends on the state"));
    }
    if USER_ONLY.contains(&id) {
        return (!matches!(access, AgentAccess::UserOnly { .. })).then(|| format!("{id} is registered as {access:?}, but is for the user only"));
    }
    if UNDECIDED.iter().any(|(undecided, _)| *undecided == id) {
        if command.availability == CommandAvailability::Available {
            return Some(format!("{id} is implemented, but nobody has decided whether it is dangerous"));
        }
        return (!matches!(access, AgentAccess::UserOnly { .. }))
            .then(|| format!("{id} is registered as {access:?}, but is for the user only until somebody decides"));
    }
    if access != AgentAccess::Harmless {
        return Some(format!("{id} is registered as {access:?}, but is not in the list that this belongs to"));
    }
    (!HARMLESS.contains(&id)).then(|| format!("{id} is in none of the lists: decide whether it is dangerous"))
}

/// Covers ADR 0006, point 8.
#[test]
fn create_when_called_should_register_every_command_with_the_permissions_decided_for_it() {
    // Act
    let commands = with_workbench(|app| CommandDispatcher::commands(app)).expect("the workbench is created once");

    // Assert
    let differences: Vec<String> = commands.iter().filter_map(difference).collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// Covers ADR 0006, point 8: each command is decided once, and no decision is left over from a command that is gone.
#[test]
fn create_when_called_should_register_exactly_the_commands_that_are_decided() {
    // Arrange
    let decided: Vec<&str> = HARMLESS
        .iter()
        .chain(USER_ONLY)
        .chain(DEPENDS_ON_STATE)
        .copied()
        .chain(DANGEROUS.iter().map(|(id, _)| *id))
        .chain(UNDECIDED.iter().map(|(id, _)| *id))
        .collect();

    // Act
    let commands = with_workbench(|app| CommandDispatcher::commands(app)).expect("the workbench is created once");

    // Assert
    let registered: BTreeSet<&str> = commands.iter().map(|command| command.id.as_str()).collect();
    let unique: BTreeSet<&str> = decided.iter().copied().collect();
    let left_over: Vec<&str> = unique.difference(&registered).copied().collect();
    assert_eq!(left_over, Vec::<&str>::new(), "these commands are not registered any more");
    assert_eq!(unique.len(), decided.len(), "a command is in more than one list");
}

/// What a command that builds or runs tests needs from an agent (TESTEXP-111).
const RUN_PROGRAMS_ALONE: &[PermissionNeed] = &[PermissionNeed::Always(&RUN_PROGRAMS)];

/// The commands that TESTEXP-113 leaves open until stage 4.
const TEST_COMMANDS_NOT_DECIDED: [&str; 12] = [
    "test.toggle-auto-detect-run-settings",
    "test.select-run-settings-file",
    "test.toggle-run-after-build",
    "test.toggle-run-in-parallel",
    "test.set-processor-architecture-auto",
    "test.set-processor-architecture-x86",
    "test.set-processor-architecture-x64",
    "test.set-processor-architecture-arm64",
    "test.toggle-play-sound",
    "test.open-playlist-file",
    "test.add-to-playlist",
    "test.open-test-log",
];

/// Covers TESTEXP-113: every command of its table is registered, with what its row says an agent needs. The rows are in the order of the table.
#[test]
fn create_when_called_should_register_every_command_of_the_test_explorer_as_its_table_says() {
    // Arrange
    let needs_run_programs = [
        "test.run-all",
        "test.run-all-in-view",
        "test.run",
        "test.run-failed",
        "test.run-not-run",
        "test.run-passed",
        "test.repeat-last-run",
        "test.run-until-failure",
        "test.debug",
        "test.debug-all",
        "test.debug-all-in-view",
        "test.debug-last-run",
        "editor.run-tests",
        "editor.debug-tests",
        "solution-explorer.run-tests",
        "solution-explorer.debug-tests",
    ];
    let harmless = [
        "test.cancel",
        "test.clear-results",
        "test.clear-all-results-in-view",
        "test.clear-all-results",
        "view.test-explorer",
        "test.select",
        "test.set-column-width",
        "test.expand",
        "test.collapse",
        "test.expand-all",
        "test.collapse-all",
        "test.open-run-menu",
        "test.open-options-menu",
        "test.open-playlist-menu",
        "test.open-context-menu",
        "test.close-menu",
        "test.go-to-test",
        "test.go-to-stack-entry",
        "test.move-column",
        "test.move-details-border",
        "test.show-output",
        "test.copy-details",
        "test.select-all-details",
        "test.clear-all-filters",
        "test.filter-by-state",
        "test.sort",
        "test.group-by",
        "test.search",
        "test.toggle-wrap-text",
    ];

    // Act
    let commands = with_workbench(|app| CommandDispatcher::commands(app)).expect("the workbench is created once");

    // Assert
    let access_of = |id: &str| commands.iter().find(|command| command.id.as_str() == id).map(|command| command.agent_access);
    for id in needs_run_programs {
        assert_eq!(access_of(id), Some(AgentAccess::NeedsPermissions(RUN_PROGRAMS_ALONE)), "{id}");
    }
    for id in harmless {
        assert_eq!(access_of(id), Some(AgentAccess::Harmless), "{id}");
    }
    for id in TEST_COMMANDS_NOT_DECIDED.into_iter().chain(["test.options"]) {
        assert!(matches!(access_of(id), Some(AgentAccess::UserOnly { .. })), "{id}: {:?}", access_of(id));
    }
}

/// Covers TESTEXP-113 and MCPOPTIONS-064: a command that is not decided is registered as not implemented and does nothing for anyone. An agent is told that
/// only the user can run it, whatever is switched on.
#[test]
fn run_when_a_test_command_is_not_decided_should_do_nothing_for_a_person_and_for_an_agent() {
    // Act
    let outcomes = with_workbench(|app| {
        let all: BTreeSet<&'static str> = CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect();
        TEST_COMMANDS_NOT_DECIDED.map(|name| {
            let id = CommandId::new(name);
            let for_a_person = CommandDispatcher::run(id, &CommandArguments::default(), app);
            let for_an_agent = CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), all.clone(), |agent_app| {
                CommandDispatcher::run(id, &CommandArguments::default(), agent_app)
            });
            (name, CommandDispatcher::command(app, id).map(|command| command.availability), for_a_person, for_an_agent)
        })
    })
    .expect("the workbench is created once");

    // Assert
    for (name, availability, for_a_person, for_an_agent) in outcomes {
        assert_eq!(availability, Some(CommandAvailability::NotImplemented), "{name}");
        assert!(matches!(for_a_person, CommandOutcome::NotImplemented { .. }), "{name} for a person: {for_a_person:?}");
        let is_for_the_user_only = matches!(&for_an_agent, CommandOutcome::Failed { message } if message.to_lowercase().contains("only the user"));
        assert!(is_for_the_user_only, "{name} for an agent: {for_an_agent:?}");
    }
}

/// Returns the permissions `command` names when it is registered.
const fn needs_of(command: &Command) -> &'static [PermissionNeed] {
    match command.agent_access {
        AgentAccess::NeedsPermissions(needs) => needs,
        AgentAccess::Harmless | AgentAccess::DependsOnState { .. } | AgentAccess::UserOnly { .. } => &[],
    }
}

/// Covers ADR 0006, point 5: each permission a command names is in the one list, says what the risk is, and is the same wherever it is named.
#[test]
fn create_when_called_should_list_every_permission_a_command_names() {
    // Act
    let (commands, permissions) =
        with_workbench(|app| (CommandDispatcher::commands(app), CommandDispatcher::permissions(app))).expect("the workbench is created once");

    // Assert
    let listed: BTreeMap<&str, AgentPermission> = permissions.iter().map(|permission| (permission.name, *permission)).collect();
    for command in &commands {
        for need in needs_of(command) {
            let permission = need.permission();
            assert_eq!(listed.get(permission.name), Some(permission), "{} names a permission that is not in the list", command.id);
        }
    }
    let shared: Vec<&str> =
        [DISCARD_UNSAVED_WORK, EXIT_RUSTIDE, DELETE_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS, PUSH, COMMIT].iter().map(|permission| permission.name).collect();
    assert_eq!(shared, ["Discard Unsaved Work", "Exit Rustide", "Delete Files", "Open Solutions", "Run Programs", "Push", "Commit"]);
    assert!(shared.iter().all(|name| listed.contains_key(name)), "listed: {listed:?}");
    assert!(permissions.iter().all(|permission| !permission.description.trim().is_empty()), "permissions: {permissions:?}");
    assert!(OPEN_SOLUTIONS.description.contains("open and close solutions"), "MCPOPTIONS-022: {}", OPEN_SOLUTIONS.description);
    assert!(COMMIT.description.contains("make, change and remove commits in your name"), "MCPOPTIONS-022: {}", COMMIT.description);
}

/// Covers MCPOPTIONS-022 and MCPOPTIONS-060: the permissions that several features share come in the order of the page, with Read the Clipboard last, and Git
/// adds its own after them. Permissions that nothing needs yet may be there or not, but in their place. The Containers window adds its own as well
/// (CONTAINERS-100), in the order of its table and after those that several features share, as Git does. Whether Git's or the window's come first in this
/// list is not decided; their place on the page is (MCPOPTIONS-022), and it is tested with the page.
#[test]
fn create_when_called_should_list_the_permissions_in_the_order_of_the_page() {
    // Arrange
    let shared = [DISCARD_UNSAVED_WORK, DELETE_FILES, PUSH, OPEN_SOLUTIONS, RUN_PROGRAMS, READ_PROGRAM_OUTPUT, EXIT_RUSTIDE, READ_THE_CLIPBOARD, COMMIT];
    // The NuGet windows add theirs after it (NUGET-043).
    let of_the_windows = [RUN_CONTAINERS, REMOVE_CONTAINERS_AND_IMAGES, READ_CONTAINER_CONTENTS, ASK_PACKAGE_SOURCES];
    let not_needed_yet = ["Rename and Move Files", "Change Closed Files"];

    // Act
    let permissions = with_workbench(|app| CommandDispatcher::permissions(app)).expect("the workbench is created once");

    // Assert
    let (early, needed): (Vec<AgentPermission>, Vec<AgentPermission>) =
        permissions.iter().copied().partition(|permission| not_needed_yet.contains(&permission.name));
    let (own, others): (Vec<AgentPermission>, Vec<AgentPermission>) = needed.into_iter().partition(|permission| of_the_windows.contains(permission));
    assert_eq!(others, shared);
    assert_eq!(own, of_the_windows);
    let place = |name: &str| permissions.iter().position(|permission| permission.name == name);
    assert!(place(READ_THE_CLIPBOARD.name) < place(RUN_CONTAINERS.name), "the window's own come after the shared ones: {permissions:?}");
    for permission in early {
        assert!(place(DELETE_FILES.name) < place(permission.name) && place(permission.name) < place(PUSH.name), "{}: {permissions:?}", permission.name);
    }
}

/// Covers CONTAINERS-100 and MCPOPTIONS-022: the names and the texts of the three permissions of the Containers window are those that the user reads on the
/// page.
#[test]
fn permissions_of_the_containers_window_when_shown_should_have_the_names_and_texts_of_the_page() {
    // Assert
    assert_eq!(
        [RUN_CONTAINERS, REMOVE_CONTAINERS_AND_IMAGES, READ_CONTAINER_CONTENTS].map(|permission| (permission.name, permission.description)),
        [
            (
                "Run Containers",
                "Agents may start and stop containers, make new ones from images, and download images. A container runs programs on this computer with whatever its image and its settings give it, such as your files and your network."
            ),
            (
                "Remove Containers and Images",
                "Agents may remove containers and images, prune both, and give an image a name that another image had. The files and the log of a removed container are gone, and nothing brings them back."
            ),
            (
                "Read Container Contents",
                "Agents may read the values of a container's environment variables and labels, the paths of its mounts and volumes, how the layers of an image were made, and descriptions, logs and files. These can hold passwords and other private text, and they lie outside the solution's folder."
            ),
        ]
    );
}

/// Covers MCPOPTIONS-022: the name and the text of the new permission are those that the user reads on the page.
#[test]
fn read_the_clipboard_when_shown_should_say_what_can_be_private() {
    // Assert
    assert_eq!(READ_THE_CLIPBOARD.name, "Read the Clipboard");
    assert_eq!(READ_THE_CLIPBOARD.description, "Agents may read and paste what you copied, also in other programs. That can be private, such as a password.");
}

/// Covers MCPOPTIONS-060: every command that pastes needs the permission or is for the user only (IMMEDIATE-020), also one that is added later or does
/// nothing yet. Copying and cutting need none.
#[test]
fn create_when_called_should_limit_every_command_that_pastes() {
    // Act
    let commands = with_workbench(|app| CommandDispatcher::commands(app)).expect("the workbench is created once");

    // Assert
    let is_limited = |command: &Command| {
        matches!(command.agent_access, AgentAccess::UserOnly { .. }) || needs_of(command).contains(&PermissionNeed::Always(&READ_THE_CLIPBOARD))
    };
    let is_pasting = |command: &Command| {
        let text = format!("{} {}", command.id, command.label).to_lowercase();
        text.contains("paste") || text.contains("clipboard history")
    };
    let pasting: Vec<&Command> = commands.iter().filter(|command| is_pasting(command)).collect();
    let open: Vec<&str> = pasting.iter().filter(|command| !is_limited(command)).map(|command| command.id.as_str()).collect();
    assert!(pasting.len() >= 3, "{pasting:?}");
    assert_eq!(open, Vec::<&str>::new(), "these paste without the permission");
    for id in ["edit.copy", "edit.cut", "edit.line-cut", "solution-explorer.copy", "solution-explorer.copy-full-path"] {
        let access = commands.iter().find(|command| command.id.as_str() == id).map(|command| command.agent_access);
        assert_eq!(access, Some(AgentAccess::Harmless), "{id}");
    }
}

/// Covers ADR 0006, point 2: a permission for some values of an argument names an argument that the command takes, so a typing error cannot open a gap.
#[test]
fn create_when_called_should_tie_permissions_only_to_arguments_the_commands_take() {
    // Act
    let commands = with_workbench(|app| CommandDispatcher::commands(app)).expect("the workbench is created once");

    // Assert
    for command in &commands {
        for need in needs_of(command) {
            if let PermissionNeed::ForArgument { parameter, values, .. } = need {
                assert!(command.parameters.iter().any(|taken| taken.name == *parameter), "{} takes no {parameter}", command.id);
                assert!(!values.is_empty(), "{} names no value of {parameter}", command.id);
            }
        }
    }
}

/// Returns what is wrong with how `kind` is registered, compared with [`QUESTIONS`], or `None` when it is as decided.
fn question_difference(kind: &QuestionKind) -> Option<String> {
    let id = kind.id;
    let registered: Vec<(&str, &[&AgentPermission])> = kind.answers.iter().map(|answer| (answer.id, answer.permissions)).collect();
    match QUESTIONS.iter().find(|(decided, _)| *decided == id) {
        None => Some(format!("{id} is not in the list: decide which of its answers are dangerous")),
        Some((_, None)) => kind.user_only.is_none().then(|| format!("{id} can be answered by agents, but is for the user only")),
        Some((_, Some(decided))) => {
            (kind.user_only.is_some() || registered != *decided).then(|| format!("{id} is registered with {registered:?}, but needs {decided:?}"))
        }
    }
}

/// Covers QUESTION-062, QUESTION-066 and ADR 0006, points 4 and 8: each kind of question is decided once, answer by answer.
#[test]
fn create_when_called_should_register_exactly_the_questions_that_are_decided() {
    // Act
    let kinds = with_workbench(|app| QuestionService::kinds(app)).expect("the workbench is created once");

    // Assert
    let differences: Vec<String> = kinds.iter().filter_map(question_difference).collect();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    let registered: BTreeSet<&str> = kinds.iter().map(|kind| kind.id).collect();
    let decided: BTreeSet<&str> = QUESTIONS.iter().map(|(id, _)| *id).collect();
    assert_eq!(registered, decided, "a decision is left over from a question that is gone");
    assert!(kinds.iter().all(|kind| !kind.description.trim().is_empty()), "{kinds:?}");
}

/// Covers ADR 0006, point 5, for the answers of questions: each permission they name is in the one list.
#[test]
fn create_when_called_should_list_every_permission_an_answer_names() {
    // Act
    let (kinds, permissions) = with_workbench(|app| (QuestionService::kinds(app), CommandDispatcher::permissions(app))).expect("the workbench is created once");

    // Assert
    let named: Vec<&AgentPermission> = kinds.iter().flat_map(|kind| kind.answers).flat_map(|answer| answer.permissions).copied().collect();
    assert_ne!(named, Vec::<&AgentPermission>::new());
    for permission in named {
        assert!(permissions.contains(permission), "{permission:?} is not in the list");
    }
}

/// Covers ADR 0006, points 3 and 9.
#[test]
fn answer_request_when_listing_the_commands_of_the_workbench_should_say_that_every_permission_is_off() {
    // Act
    let response = with_workbench(|app| answer_request(AutomationRequest::ListCommands, app)).expect("the workbench is created once");

    // Assert
    let AutomationResponse::Commands { commands } = response else { panic!("unexpected response: {response:?}") };
    let mut dangerous = BTreeSet::new();
    for command in &commands {
        if let AgentAccessDescription::NeedsPermissions { permissions } = &command.agent_access {
            assert!(permissions.iter().all(|permission| !permission.is_on), "{}: {permissions:?}", command.id);
            dangerous.insert(command.id.as_str());
        }
    }
    assert_eq!(dangerous, DANGEROUS.iter().map(|(id, _)| *id).collect());
}
