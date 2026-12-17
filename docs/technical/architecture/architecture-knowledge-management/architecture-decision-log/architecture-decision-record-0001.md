# ADR 0001: Commands, menus, tool windows and the solution service

- **Status:** accepted
- **Date:** 2026-12-17

## Context

AGENTS.md rule 57 asks that every extension point have its contract recorded before a feature uses it. The Solution
Explorer is the first feature crate. It needs to add commands, show menus, appear as a tool window and read the open
solution, without the shell knowing it exists.

## Decision

The shell (`rustide-user-interface`, L4) offers four extension points. A built-in feature and an outside extension use
them the same way.

1. **Commands.** A feature registers each of its actions as a `Command` (`rustide-commands`): a stable id
   (`<area>.<action>`, for example `solution-explorer.collapse-all`), a label, an optional shortcut text and icon name,
   and its availability. It registers a handler for the command with the shell's `CommandDispatcher` global. Every
   menu row, toolbar button and keybinding runs a command by id through the dispatcher, never a handler directly.
   Running a command that is marked not implemented, or that has no handler, does not fail silently: the dispatcher
   writes a status bar message saying that the command is not available yet (rule 30). Registering an id twice is an
   error.
2. **Menus.** A menu is data: a list of `MenuItem` values (a command id, a disabled command id, a submenu or a
   separator). The shell draws every menu, the menu strip's drop-downs and every context menu, with one control,
   `MenuPopup`, so all menus look and behave alike. A feature that wants a context menu builds the item list and asks
   the shell to show it at a window position.
3. **Tool windows.** A feature contributes a tool window as a gpui view that implements `Render` and `Focusable`,
   wrapped in a `ToolWindowEntry` with its title. The shell draws the frame (title bar, accent line when the window
   holds focus, title bar buttons, border) and places the window. The feature draws only the content.
4. **Services.** The shell owns the session services features read: `SolutionService` (the open solution, its
   current `SolutionTree` snapshot and its load state) and `StatusMessage` (the status bar text). Features observe
   them and never reach into each other.

Lists and trees are drawn with the shell's `TreeView`, which renders only the visible rows. A feature gives it a
flattened list of visible rows and reacts to its events.

## Consequences

- A feature crate depends on `rustide-user-interface`, `rustide-commands`, `rustide-theme` and `rustide-workspace`,
  never on another feature crate. `cargo xtask layers` checks this.
- Removing the Solution Explorer crate leaves the shell running with an empty tool window area.
- The automation interface (rule 22) and the MCP server (rule 62) run commands through the same dispatcher; see
  ADR 0002, which extends the command contract with parameters, outcomes and key bindings and adds registered state.
