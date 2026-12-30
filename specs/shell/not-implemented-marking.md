# Marking of what is not implemented

Observed in: not observed; this is Rustide's own development aid, not a behavior of the product Rustide recreates
Observer: none; written from the operator's request of 2026-12-18
Sources: AGENTS.md rule 30 ("Not implemented is red")

## Summary

Rustide shows many menu entries, toolbar buttons and options before the behavior behind them exists, so that its
layout matches the product from the start. Running one of them only reports that it is not implemented (AGENTS.md
rule 30). So that what remains to be done is visible at a glance, without clicking, hovering or opening anything,
every such control is drawn in red from the moment it shows. The marking follows the command registry: a control is
red exactly while the command it runs is registered as not implemented, and turns normal by itself when the command is
implemented.

## Requirements

- **NOTDONE-001** — **Menu rows**: a menu row whose command is registered as not implemented draws its label and its
  shortcut text in the not-implemented red (THEMEDARK-108), in the menu strip's menus, in submenus and in context
  menus alike. The red holds whether the row is enabled or dimmed, and while it is highlighted under the pointer or the
  keyboard (its highlight fill and border are drawn as usual, THEMEDARK-048). The row's icon, if it has one, is marked
  as NOTDONE-003 says. A not-implemented row still opens, runs and reports as it did before (rule 30); only its colors
  change.
- **NOTDONE-002** — **Submenu rows and menu titles**: a row that opens a submenu is drawn in the red when no command
  row in that submenu, at any depth, is implemented, which includes a submenu with no command rows at all, since
  opening it offers nothing that works (revised 2026-12-18 after the first build showed empty submenus such as File >
  New drawn as usual, against the operator's "if I click it and nothing happens, it is red"). When at least one command
  row inside is implemented it is drawn as usual. The submenu arrow takes the same mark as the label. A red submenu with
  no rows at all does not open; one with red rows opens and shows them (decision, 2026-12-30). A menu title of
  the menu strip (File, Edit, ...) follows the same rule for its menu: red when no command row in it, at any depth, is
  implemented, including a menu with no rows.
- **NOTDONE-003** — **Toolbar buttons and icons**: a toolbar button whose command is not implemented, in the main
  window's toolbar row or in a tool window's toolbar, is drawn with a translucent wash of the not-implemented red
  (THEMEDARK-109) over its icon's 16 × 16 square, so the icon reads as red while its shape stays visible; a drop-down
  arrow beside the icon takes the red too. The wash is there in every state of the button: at rest, under the
  pointer, pressed and checked. The button's tooltip is unchanged. Icons of menu rows (NOTDONE-001) get the same wash.
- **NOTDONE-004** — **Options and other controls**: any other control whose action is a command (a check box, a
  drop-down list, a button in a dialog or a settings page, a status bar item) follows the same rule: its text is drawn
  in the red, or its icon gets the wash when it has no text, while its command is not implemented.
- **NOTDONE-005** — **One source of truth**: whether a control is marked depends only on its command, read from the
  command registry when the control is drawn. A command counts as implemented when it is registered as available and
  something handles it; a command registered as not implemented, one registered as available with no handler (running
  it does nothing), and an id that is not registered at all all count as not implemented (operator's test, 2026-12-18:
  "if I click it and nothing happens, it is red"). Registering a command as implemented with its handler removes the
  mark the next time the control is drawn, with no change to the control itself. A command can also be registered as
  implemented only with a certain argument, as Rename is with a new name while there is no box that asks for one: its
  controls, which give no arguments, are marked and do nothing but say that it is not available, an agent that gives
  the argument runs it, and `tools/list` describes it as a command that works.
- **NOTDONE-006** — **Automation**: what a person sees, an agent can read (AGENTS.md rule 61). Every menu row in the
  menu state (`shell.menus`, and any context menu a feature's state shows) carries `isImplemented`: `false` for a
  command row whose command is not implemented, and, for a submenu row, `false` exactly when NOTDONE-002 draws it red.
  Each menu of `shell.menus` carries `isImplemented` too, `false` exactly when NOTDONE-002 draws its title red.
  Separator rows carry nothing. Every toolbar that is on screen is listed in its owner's state, with its buttons'
  command, tooltip and `isImplemented`, whether or not a solution is open: the Solution Explorer's toolbar in
  `solution-explorer.tree`, and the main window's toolbar row in the shell's state once it holds its first buttons
  (navigation history, NAVHIST-001).
- **NOTDONE-007** — **Built, but nothing here** (operator, 2026-12-30: "i see the Breakpoint and Git entries red, even
  though that functionality is already done"; decision). A submenu whose rows a feature gives is not red when that feature
  has none for the place where the menu opens: its row is dimmed, as a command that cannot run now, has its arrow, and
  cannot be opened. Whether it is so follows from what is registered, never from a mark of the menu: a submenu for which
  no feature has registered rows is red (NOTDONE-002); one for which a feature has registered them and gives none now, or
  only hidden ones, is dimmed; one with rows follows NOTDONE-002. It holds in every menu whose submenus features fill: the
  menu strip, the context menu of the editor, and the "Git" submenu of the Solution Explorer. In the state such a row has
  `isEnabled` `false`, `isImplemented` `true` and empty `rows`; submenus that open have no `isEnabled`. A dimmed submenu
  counts as implemented for the menu that it is in.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Not-implemented red, text (THEMEDARK-108) | #F25C5C | chosen for Rustide: legible on the menu background #1F1F1F and on the highlighted row #3D3D3D |
| Not-implemented wash over icons (THEMEDARK-109) | #F25C5C at 55% opacity | chosen for Rustide: the light icon strokes still show through |

## Edge cases

- A command that is implemented but cannot run in the current state (a dimmed row such as Paste with nothing copied)
  is not red; it is dimmed as before.
- A row or button for a command id that is not registered at all is drawn as not implemented, since running it does
  nothing (NOTDONE-005).
- A submenu of a feature that has nothing to offer for a file is dimmed and not red (NOTDONE-007).
- A box whose typing runs a command that is not implemented, such as the Solution Explorer search box, draws its
  placeholder text in the red (NOTDONE-004).
- A control that is a feature's own (not a command), such as the text in the editor or a tree row, is never marked.

## Out of scope

- A setting to turn the marking off. It stays on while Rustide has unimplemented commands.
- Marking keyboard shortcuts in places other than menu rows (the command search, when it exists, follows NOTDONE-004).
