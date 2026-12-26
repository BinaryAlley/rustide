//! The keys of the Solution Explorer's tree (SETREE-033 to SETREE-037).

use gpui::{Context, KeyDownEvent, Keystroke, Window};
use rustide_commands::CommandId;
use rustide_user_interface::is_context_menu_key;
use rustide_workspace::NodeId;

use crate::{
    SolutionExplorer,
    explorer_commands::{COLLAPSE_NODE, EXPAND_ALL_DESCENDANTS, EXPAND_NODE, REMOVE, SELECT_NODE, STOP_FILE_OPERATION},
    explorer_tree::{ArrowStep, ExplorerTree},
    search_box::run_later,
    typed_word::TypedWord,
};

/// Returns the command that the sign key `key` stands for, or `None` for any other key. Platforms call the keys of the numeric pad by their character or by a
/// name, and with the character they cannot be told apart from the main keys (SETREE-036).
fn sign_command(key: &str) -> Option<CommandId> {
    match key {
        "+" | "add" => Some(EXPAND_NODE),
        "-" | "subtract" => Some(COLLAPSE_NODE),
        "*" | "multiply" => Some(EXPAND_ALL_DESCENDANTS),
        _ => None,
    }
}

/// Returns the text that `keystroke` types, or `None` when it types none, as with Ctrl or Alt held down.
fn typed_text(keystroke: &Keystroke) -> Option<&str> {
    let modifiers = keystroke.modifiers;
    if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
        return None;
    }
    keystroke.key_char.as_deref().filter(|text| !text.is_empty() && !text.contains(char::is_control))
}

impl SolutionExplorer {
    /// Handles a key pressed in the tree: the keys that go through it, Enter (SETREE-033 to SETREE-036), Esc (FILEOP-004, SESEARCH-023) and letters
    /// (SETREE-037). The keys for the context menu are those of the tree control (SECTX-001). The search box is inside the tree's focus, but handles these keys
    /// itself.
    pub(crate) fn tree_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let keystroke = &event.keystroke;
        let is_used = if is_context_menu_key(keystroke) {
            self.tree_view.update(context, |tree_view, tree_context| tree_view.key_down(event, tree_context))
        } else {
            !keystroke.modifiers.modified() && self.press_key(&keystroke.key, window, context)
        };
        if is_used || typed_text(keystroke).is_some_and(|text| self.type_text(text, &keystroke.key, context)) {
            context.stop_propagation();
        }
    }

    /// Does what `key`, pressed without modifiers, means in the tree, and returns whether it means anything there.
    fn press_key(&mut self, key: &str, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        match key {
            "enter" => self.activate_selected(context),
            "up" | "down" => self.select_by_key(self.shown_tree().and_then(|tree| tree.neighbor_of_selected(key == "down")), context),
            "home" => self.select_by_key(self.shown_tree().and_then(|tree| tree.node_at(0)), context),
            "end" => self.select_by_key(self.shown_tree().and_then(|tree| tree.node_at(tree.rows().row_count().checked_sub(1)?)), context),
            "pageup" | "pagedown" => {
                // One row less than fit, so that the row selected before stays in view (SETREE-035).
                let page = self.tree_view.read(context).rows_in_view(context).saturating_sub(1).max(1);
                self.select_by_key(self.shown_tree().and_then(|tree| tree.node_at_distance(page, key == "pagedown")), context);
            }
            "left" | "right" => {
                if let Some(step) = self.shown_tree().and_then(|tree| tree.arrow_step(key == "right")) {
                    let (command, node_id) = match step {
                        ArrowStep::Expand(node_id) => (EXPAND_NODE, node_id),
                        ArrowStep::Collapse(node_id) => (COLLAPSE_NODE, node_id),
                        ArrowStep::Select(node_id) => (SELECT_NODE, node_id),
                    };
                    self.run_on_node(vec![command], node_id, context);
                }
            }
            "escape" if self.operations.is_running() => run_later(STOP_FILE_OPERATION, context),
            "escape" => return self.escape_from_tree(window, context),
            // The shortcut does nothing while the command is disabled, so this is a reference that cannot go. The command says why (REFS-021).
            "delete" if self.is_reference_selected() => self.run_on_selected(REMOVE, context),
            _ => return false,
        }
        true
    }

    /// Runs `command` on the selected node.
    fn run_on_selected(&self, command: CommandId, context: &mut Context<'_, Self>) {
        if let Some(node_id) = self.shown_tree().and_then(ExplorerTree::selected) {
            self.run_on_node(vec![command], node_id, context);
        }
    }

    /// Selects `node_id`, which a key goes to, if there is one.
    fn select_by_key(&self, node_id: Option<NodeId>, context: &mut Context<'_, Self>) {
        if let Some(node_id) = node_id {
            self.run_on_node(vec![SELECT_NODE], node_id, context);
        }
    }

    /// Selects the row that begins with the word being typed after `text` is added to it with the key `key` (SETREE-037), or does what the key stands for when
    /// it is a sign that does not belong to the word (SETREE-036). Returns whether the key was used.
    fn type_text(&mut self, text: &str, key: &str, context: &mut Context<'_, Self>) -> bool {
        let word = TypedWord::after(self.typed_word.as_ref(), text, context.background_executor().now());
        let is_first = word.text() == text;
        let found = self.shown_tree().and_then(|tree| tree.next_beginning_with(word.text(), is_first));
        if let Some(command) = sign_command(key).filter(|_| is_first || found.is_none()) {
            self.typed_word = None;
            self.press_sign(command, context);
            return true;
        }
        if is_first && text.trim().is_empty() {
            return false;
        }
        self.typed_word = Some(word);
        self.select_by_key(found, context);
        true
    }

    /// Runs `command`, which a sign key stands for, on the selected node, if there is anything it can do there.
    fn press_sign(&self, command: CommandId, context: &mut Context<'_, Self>) {
        let Some((tree, node_id)) = self.shown_tree().and_then(|tree| tree.selected().map(|node_id| (tree, node_id))) else { return };
        let is_solution = tree.solution_tree().root() == node_id;
        if tree.has_children(node_id) && (!is_solution || command == EXPAND_ALL_DESCENDANTS) {
            self.run_on_node(vec![command], node_id, context);
        }
    }
}
