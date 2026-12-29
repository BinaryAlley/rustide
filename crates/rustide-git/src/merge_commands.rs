//! The commands of the merge editor (MERGEEDITOR-080). `git.accept-merge` is an operation of Git and is registered with the others.

use std::{path::Path, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_text::MergeSide;
use rustide_user_interface::{CommandDispatcher, DocumentEntry, FileAccess, active_document, share_argument};

use crate::{
    BlockChoice, BlockDirection, GitService,
    changes_questions::absolute_path,
    compared_commits_commands::ended,
    merge_editor_tab::MergeEditorTab,
    merge_editor_view::MergeMenu,
    merge_look::{MergeLayout, MergeSplitter},
    merge_part::MergePart,
    merge_reading::check_can_merge,
};

/// Opens the merge editor of a file in conflict (MERGEEDITOR-001).
pub(crate) const MERGE_FILE: CommandId = CommandId::new("git.merge-file");

/// Reads the versions anew (MERGEEDITOR-065).
pub(crate) const LOAD_MERGE_AGAIN: CommandId = CommandId::new("git.load-merge-again");

/// Where the keys of the merge editor work (MERGEEDITOR-020).
pub(crate) const MERGE_KEY_CONTEXT: &str = "MergeEditor";

/// Why a command does nothing while another tab is active.
pub(crate) const NO_MERGE_EDITOR: &str = "The active tab is no merge editor.";

/// Why a merge cannot be accepted or read while another repository is shown.
pub(crate) const OTHER_REPOSITORY: &str = "The file is in another repository than the one that is shown.";

/// The input of [`MERGE_FILE`].
const PATH: &[CommandParameter] =
    &[CommandParameter { name: "path", description: "The path of the file in conflict.", kind: ParameterKind::Path, is_required: true }];

/// The input of the commands that take a side.
const BLOCK: &[CommandParameter] = &[CommandParameter {
    name: "block",
    description: "The number of the block, from 1, as git.merge-editor gives it; the block at the caret when left out.",
    kind: ParameterKind::Text,
    is_required: false,
}];

/// Accepts the merge (MERGEEDITOR-060). It is registered with the operations of Git.
pub(crate) const ACCEPT_MERGE: CommandId = CommandId::new("git.accept-merge");

/// Goes to the next block (MERGEEDITOR-050).
pub(crate) const NEXT_DIFFERENCE: CommandId = CommandId::new("git.merge-next-difference");

/// Goes to the previous block.
pub(crate) const PREVIOUS_DIFFERENCE: CommandId = CommandId::new("git.merge-previous-difference");

/// Goes to the next conflict.
pub(crate) const NEXT_CONFLICT: CommandId = CommandId::new("git.merge-next-conflict");

/// Goes to the previous conflict.
pub(crate) const PREVIOUS_CONFLICT: CommandId = CommandId::new("git.merge-previous-conflict");

/// Marks only conflicts, or every block (MERGEEDITOR-053).
pub(crate) const SHOW_CONFLICTS_ONLY: CommandId = CommandId::new("git.merge-show-conflicts-only");

/// Marks the changed words, or does not (MERGEEDITOR-024).
pub(crate) const SHOW_WORD_DIFFERENCES: CommandId = CommandId::new("git.merge-show-word-differences");

/// Puts the texts side by side (MERGEEDITOR-014).
pub(crate) const VERTICAL_VIEW: CommandId = CommandId::new("git.merge-vertical-view");

/// Puts them below each other.
pub(crate) const HORIZONTAL_VIEW: CommandId = CommandId::new("git.merge-horizontal-view");

/// Puts the result below the two others.
pub(crate) const MIXED_VIEW: CommandId = CommandId::new("git.merge-mixed-view");

/// Moves a splitter (MERGEEDITOR-015).
pub(crate) const MOVE_SPLITTER: CommandId = CommandId::new("git.merge-move-splitter");

/// Opens the menu of the gear (MERGEEDITOR-020).
pub(crate) const SHOW_OPTIONS: CommandId = CommandId::new("git.merge-show-options");

/// Opens the menu of "Compare".
pub(crate) const SHOW_COMPARISONS: CommandId = CommandId::new("git.merge-show-comparisons");

/// Gives the focus to the incoming text, the result and the current text.
pub(crate) const FOCUS_COMMANDS: [CommandId; 3] =
    [CommandId::new("git.merge-focus-incoming"), CommandId::new("git.merge-focus-result"), CommandId::new("git.merge-focus-current")];

/// The input of [`MOVE_SPLITTER`].
const SPLITTER_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "splitter", description: "Which splitter: first or second, from the top left on.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "share",
        description: "The share of the room that is before it, from 0.05 to 0.95. No part gets smaller than a twentieth.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Registers the commands, which open their tabs with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_merge_commands(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let merged = service.downgrade();
    let open = Command::new(MERGE_FILE, "Merge...").with_parameters(PATH).with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let git = merged.upgrade().ok_or_else(ended)?;
        open_merge(&git, arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?, run_app)
    });
    CommandDispatcher::register(app, open, Some(run))?;
    register_moving(app)?;
    register_taking(app)?;
    let focusing = [("Focus Incoming", "Alt+1"), ("Focus Result", "Alt+2"), ("Focus Current", "Alt+3")];
    for ((id, (label, key)), part) in FOCUS_COMMANDS.into_iter().zip(focusing).zip(MergePart::ALL) {
        register_in_tab(app, in_merge_editor(id, label).with_shortcut(key), MergeEditorTab::is_loaded, move |tab, _, context| {
            tab.focus_part(part, context);
            Ok(())
        })?;
    }
    let load = Command::new(LOAD_MERGE_AGAIN, "Load Again").with_agent_access(AgentAccess::Harmless);
    register_in_tab(app, load, MergeEditorTab::can_load_again, |tab, _, context| tab.load(context))?;
    register_looks(app)
}

/// Returns the command that takes `side` of a block.
pub(crate) const fn take_command(side: MergeSide) -> CommandId {
    match side {
        MergeSide::Incoming => CommandId::new("git.merge-take-incoming"),
        MergeSide::Current => CommandId::new("git.merge-take-current"),
    }
}

/// Returns the command that takes `side` of every conflict.
pub(crate) const fn take_all_command(side: MergeSide) -> CommandId {
    match side {
        MergeSide::Incoming => CommandId::new("git.merge-take-all-incoming"),
        MergeSide::Current => CommandId::new("git.merge-take-all-current"),
    }
}

/// Registers the commands that change how the merge editor looks, and those that open its menus (MERGEEDITOR-014, MERGEEDITOR-020).
fn register_looks(app: &mut App) -> Result<(), CommandError> {
    for (id, label, layout) in [
        (VERTICAL_VIEW, "Vertical View", MergeLayout::Vertical),
        (HORIZONTAL_VIEW, "Horizontal View", MergeLayout::Horizontal),
        (MIXED_VIEW, "Mixed View", MergeLayout::Mixed),
    ] {
        register_in_tab(app, in_merge_editor(id, label), MergeEditorTab::is_loaded, move |tab, _, context| {
            tab.change_look(|look| look.arrange(layout), context);
            Ok(())
        })?;
    }
    register_in_tab(app, in_merge_editor(SHOW_CONFLICTS_ONLY, "Show Conflicts Only"), MergeEditorTab::is_loaded, |tab, _, context| {
        tab.change_look(|look| look.shows_conflicts_only = !look.shows_conflicts_only, context);
        Ok(())
    })?;
    register_in_tab(app, in_merge_editor(SHOW_WORD_DIFFERENCES, "Show Word Diffs"), MergeEditorTab::is_loaded, |tab, _, context| {
        tab.change_look(|look| look.marks_words = !look.marks_words, context);
        Ok(())
    })?;
    let moving = in_merge_editor(MOVE_SPLITTER, "Move Splitter").with_parameters(SPLITTER_PARAMETERS);
    register_in_tab(app, moving, MergeEditorTab::is_loaded, |tab, arguments, context| {
        let named = arguments.get("splitter").unwrap_or_default();
        let splitter = MergeSplitter::ALL.into_iter().find(|splitter| splitter.name() == named);
        let splitter = splitter.ok_or_else(|| format!("The splitter is first or second, not \"{named}\"."))?;
        let share = share_argument(arguments)?;
        tab.change_look(|look| look.move_splitter(splitter, share), context);
        Ok(())
    })?;
    for (id, label, menu) in
        [(SHOW_OPTIONS, "Merge Editor Options", MergeMenu::Options), (SHOW_COMPARISONS, "Compare Versions of the Merge", MergeMenu::Comparisons)]
    {
        register_in_tab(app, in_merge_editor(id, label), MergeEditorTab::is_loaded, move |tab, _, context| {
            tab.want_menu(menu, context);
            Ok(())
        })?;
    }
    Ok(())
}

/// Returns the merge editor in the active tab.
pub(crate) fn active_merge_tab(app: &App) -> Option<Entity<MergeEditorTab>> {
    active_document(app)?.view().clone().downcast().ok()
}

/// Registers the commands that go from block to block (MERGEEDITOR-050).
fn register_moving(app: &mut App) -> Result<(), CommandError> {
    for (id, label, key, direction, choice) in [
        (NEXT_DIFFERENCE, "Next Difference", "F8", BlockDirection::Next, BlockChoice::Every),
        (PREVIOUS_DIFFERENCE, "Previous Difference", "Shift+F8", BlockDirection::Previous, BlockChoice::Every),
        (NEXT_CONFLICT, "Next Conflict", "F9", BlockDirection::Next, BlockChoice::Conflicts),
        (PREVIOUS_CONFLICT, "Previous Conflict", "Shift+F9", BlockDirection::Previous, BlockChoice::Conflicts),
    ] {
        // The blocks that are no conflicts are not to be seen while only conflicts are shown (MERGEEDITOR-053).
        let can_go = move |tab: &MergeEditorTab| tab.is_loaded() && (choice == BlockChoice::Conflicts || !tab.look().shows_conflicts_only);
        register_in_tab(app, in_merge_editor(id, label).with_shortcut(key), can_go, move |tab, _, context| tab.go_to_neighbor(direction, choice, context))?;
    }
    Ok(())
}

/// Registers the commands that take a side of a block, or of every conflict (MERGEEDITOR-036, MERGEEDITOR-037).
fn register_taking(app: &mut App) -> Result<(), CommandError> {
    for (label, key, side) in [("Take Incoming", "F10", MergeSide::Incoming), ("Take Current", "F11", MergeSide::Current)] {
        let command = in_merge_editor(take_command(side), label).with_shortcut(key).with_parameters(BLOCK);
        register_in_tab(app, command, MergeEditorTab::is_loaded, move |tab, arguments, context| tab.toggle(block_argument(arguments)?, side, context))?;
    }
    for (label, side) in [("Take All Incoming", MergeSide::Incoming), ("Take All Current", MergeSide::Current)] {
        register_in_tab(app, in_merge_editor(take_all_command(side), label), MergeEditorTab::is_loaded, move |tab, _, context| tab.toggle_all(side, context))?;
    }
    Ok(())
}

/// Returns the command `id` with `label`, whose keys work only in the merge editor.
const fn in_merge_editor(id: CommandId, label: &'static str) -> Command {
    Command::new(id, label).with_shortcut_context(MERGE_KEY_CONTEXT).with_preferred_context(MERGE_KEY_CONTEXT).with_agent_access(AgentAccess::Harmless)
}

/// Registers `command`, which runs `run` with the merge editor in the active tab and is enabled while `can_run` says so of it.
fn register_in_tab(
    app: &mut App,
    command: Command,
    can_run: impl Fn(&MergeEditorTab) -> bool + 'static,
    run: impl Fn(&mut MergeEditorTab, &CommandArguments, &mut Context<'_, MergeEditorTab>) -> Result<(), String> + 'static,
) -> Result<(), CommandError> {
    let id = command.id;
    let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let tab = active_merge_tab(run_app).ok_or_else(|| NO_MERGE_EDITOR.to_owned())?;
        tab.update(run_app, |merging, context| run(merging, arguments, context))
    });
    CommandDispatcher::register(app, command, Some(handler))?;
    let is_enabled = move |enabled_app: &App| active_merge_tab(enabled_app).is_some_and(|tab| can_run(tab.read(enabled_app)));
    CommandDispatcher::set_enablement(app, id, Rc::new(is_enabled));
    Ok(())
}

/// Returns the index of the block that `arguments` name, or `None` for the one at the caret.
///
/// # Errors
///
/// Returns that it is no number of a block.
fn block_argument(arguments: &CommandArguments) -> Result<Option<usize>, String> {
    let Some(given) = arguments.get("block") else { return Ok(None) };
    let number = given.trim().parse::<usize>().ok().and_then(|number| number.checked_sub(1));
    number.map(Some).ok_or_else(|| format!("The argument block is a number from 1 on, not \"{given}\"."))
}

/// Opens the merge editor of the file at `path` in the repository of `service`, or brings the one forward that is open for it with everything decided
/// (MERGEEDITOR-001, MERGEEDITOR-004).
///
/// # Errors
///
/// Returns why nothing opens: there is no usable repository, the file is not in conflict there or a side has deleted it, or an agent may not use it.
fn open_merge(service: &Entity<GitService>, path: &str, app: &mut App) -> Result<(), String> {
    let access = FileAccess::now(app);
    if Path::new(path).is_absolute() {
        // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
        access.check(Path::new(path), None)?;
    }
    let git = service.read(app);
    let snapshot = git.state().usable_snapshot()?;
    let place = snapshot.named_place(path)?.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
    let (top_folder, documents) = (snapshot.top_folder.clone(), git.documents_well());
    let file = absolute_path(&top_folder, &place);
    access.check(&file, None)?;
    let open = documents.read(app).documents().into_iter().find_map(|entry| {
        let tab = entry.view().clone().downcast::<MergeEditorTab>().ok()?;
        tab.read(app).is_of(&top_folder, &place).then(|| (entry.path().to_path_buf(), tab))
    });
    if let Some((identifier, tab)) = open {
        // A tab without texts tries once more: it can have been closed to the agent that opened it.
        if !tab.read(app).is_loaded() && !tab.read(app).is_reading() {
            tab.update(app, MergeEditorTab::load)?;
        }
        return documents.update(app, |well, context| well.activate(&identifier, context)).map_err(|error| error.to_string());
    }
    check_can_merge(snapshot, &place)?;
    let view = app.new(|context| MergeEditorTab::new(service, &documents, top_folder, (place, file), context));
    view.update(app, MergeEditorTab::load)?;
    let entry = DocumentEntry::new(&view, app);
    documents.update(app, |well, context| well.open(entry, context));
    Ok(())
}
