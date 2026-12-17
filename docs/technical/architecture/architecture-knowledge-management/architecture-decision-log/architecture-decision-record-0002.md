# ADR 0002: Command arguments, key bindings, registered state and automation

- **Status:** accepted
- **Date:** 2026-12-17

## Context

AGENTS.md rules 22 and 61 to 63 ask that an agent can do everything a user can do, through the same commands, and see
everything a user can see. The commands of ADR 0001 took no input and needed a window, so they could not run headless
or say whether they worked. Shortcut texts were shown in menus and tooltips but no key ran them.

## Decision

This extends the command extension point of ADR 0001 and adds two more.

1. **Command parameters and outcomes.** A `Command` lists its `CommandParameter`s (name, description, kind `Text` or
   `Path`, required or not). A handler gets the `CommandArguments` and the app, but no window, and returns
   `Result<(), String>`. `CommandDispatcher::run` checks the arguments against the parameters and returns a
   `CommandOutcome`: `Completed`, `NotImplemented`, `Failed` or `Unknown`. A user's click gives its input by where it
   lands: a tree click runs `solution-explorer.select-node` with the node's key, exactly as an agent would.
2. **Key bindings.** A command's shortcut text is also its key binding; there is no second keymap.
   `shortcut_keystrokes` turns the text (`Ctrl+Shift+O`, `Ctrl+[, S`, `Del`) into keystrokes, and
   `install_key_bindings` binds every registered shortcut to one action, `RunCommandAction`, which the main window
   handles by running the command. A command may set `shortcut_context` to the key context of the view that must hold
   the focus (the Solution Explorer's is `SolutionExplorer`); without one, the shortcut works anywhere in the window.
3. **Registered state.** A feature registers what it shows with the `StateRegistry` global: an id
   (`<area>.<thing>`), a description, and a reader that returns the current value as JSON. The shell registers
   `shell.status-bar`, `shell.menus` and `workspace.solution`; the Solution Explorer registers `solution-explorer.tree`.
4. **Automation.** `rustide-automation` (L4) answers four requests (list commands, run a command, list states, read a
   state) from the dispatcher and the registry alone, so it knows no feature. Requests are answered on the user
   interface thread between frames; clients wait on their own thread. The desktop app also listens on a loopback port,
   publishing the port and a random token in a file only the user can read; `rustide-cli mcp` either runs a headless
   workbench in its own process or attaches through that file. MCP tools are generated from the listed commands and
   states, never written per feature, and the MCP server refuses `Path` arguments outside the open solution's folder
   and the folders it was given.

The desktop app and the command-line app build the same `Workbench` (the `rustide` library crate): the services, every
built-in feature and the key bindings.

## Consequences

- A new feature makes its actions automatable by registering commands with parameters, and its view readable by
  registering a state. It writes no automation or MCP code.
- Command handlers that need a window cannot exist; anything that needs one (opening a context menu at the pointer)
  happens in the view, after the command has changed the state.
- There is no undo stack yet, so commands that agents run cannot be undone; none of the current ones edits files.
- Two commands with the same shortcut in the same context (the Solution Explorer's Remove and Delete both show `Del`)
  bind the same keys; the one registered last wins until commands can tell which applies to the selected node.
