# ADR 0008: The window layout has a file of its own

- **Status:** accepted
- **Date:** 2026-12-20

## Context

Rustide forgets with every exit where the tool windows were and how large the main window was. The layout belongs to the
user and not to a solution (DOCK-049), so it goes into Rustide's settings folder, but not into `settings.json`: it is
larger, changes often, and is a tree instead of a flat list of names (ADR 0004). The file outlives every version of
Rustide, and several Rustides can write it at once.

## Decision

1. **One JSON file, `window-layout.json`, beside `settings.json`.** It is read and written by the same code: a lock that
   other Rustide processes respect, a new file in place of the old one in one step, and `window-layout.broken.json` for a
   file that makes no sense.
2. **`format` is a number**, 1 at first. It goes up only when an older Rustide would misread the file; what is merely new
   is added without that. A Rustide that meets a higher number neither uses nor changes the file (DOCK-052).
3. **Every other name at the top is a section that is complete in itself**: `mainWindow` and `toolWindows` at first. A
   write replaces the sections that changed and keeps all others, also those it does not know. So two Rustides never mix
   halves of one layout. `toolbars` has the commands of the toolbars that the user has `hidden`, such as
   `view.toolbar-standard` (added 2026-12-24, without a new `format`: an older Rustide keeps it and does not use it).
4. **`toolWindows` is a tree.** `docked` has nodes of the kind `split` (an `axis` and `children`, each with its `share`
   of the room), `documents` (exactly one) and `group` (its `windows` in order, the `selected` one, and `isAutoHidden`).
   `floating` has groups with a place. `closed` names the windows that are closed; they still stand in the group to which
   they come back. `lastDockedHere` in a group names the windows that Dock puts back there. Nothing refers to anything
   by a number. `slidOutSizes` has the `width` and the `height` that a window slides into view with, by its identifier,
   for the windows that the user has resized (added 2026-12-24, without a new `format`: an older Rustide ignores it).
   `toolWindows` is always the usual arrangement. The section `toolWindowArrangements` has the others, each a tree like
   `toolWindows` under the name that a feature gave it, such as `debugging` (DOCK-064; added 2026-12-24 in the same way: an
   older Rustide keeps the section as it is). A name that no feature uses any more stays in it.
5. **Places and sizes are whole logical pixels**, with the identifier of the monitor, because the same numbers can mean
   two monitors where each has a scaling of its own. On a desktop that does not let a program choose places, as on
   Wayland, only sizes are written for the main window. Floating tool windows are inside the main window there (DOCK-070);
   their places count from its corner and have no monitor (added 2026-12-24, without a new `format`: an older Rustide reads
   them as places without a monitor). A floating group that the user made a window of the desktop there (DOCK-071) also has
   `ownWindow` with the `width` and the `height` of that window, beside the place that it had as a panel (added 2026-12-24 in
   the same way: an older Rustide ignores it and shows a panel).
6. **Tool windows are named by their identifiers**, such as `find-in-files`, which therefore never change. A name that
   nobody registers stays where it is in the file.

```json
{
  "format": 1,
  "mainWindow": { "x": 320, "y": 120, "width": 1280, "height": 800, "monitor": "5b0c...", "isMaximized": true },
  "toolWindows": {
    "docked": {
      "kind": "split", "axis": "row",
      "children": [
        { "share": 0.77, "node": { "kind": "documents" } },
        { "share": 0.23, "node": { "kind": "group", "windows": ["solution-explorer"], "selected": "solution-explorer", "lastDockedHere": ["find-in-files"] } }
      ]
    },
    "floating": [
      { "windows": ["find-in-files"], "selected": "find-in-files", "x": 2100, "y": 140, "width": 538, "height": 569, "monitor": "91fe..." }
    ],
    "closed": ["find-in-files"]
  },
  "toolbars": { "hidden": ["view.toolbar-standard"] }
}
```

## Consequences

- A tool window's identifier is a promise from its first release on, also for extensions.
- Other things that belong to the windows, such as the size of a dialog, can become sections without a new format.
- A layout that a person has made impossible by hand is set aside as a whole, with the size of the main window.
