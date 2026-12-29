# Main window

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; toolbar button states (MAINWIN-039 to MAINWIN-043) by an agent session,
2026-12-18, from three captures of the toolbar's left end
Sources: operator-provided captures of the product (not kept in the repository). For the progress on the
taskbar button: https://learn.microsoft.com/en-us/windows/win32/uxguide/winenv-taskbar,
https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist3-setprogressstate,
https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist3-setprogressvalue,
https://learn.microsoft.com/en-us/windows/win32/shell/taskbar-extensions,
https://developer.apple.com/documentation/appkit/nsdocktile and https://wiki.ubuntu.com/Unity/LauncherAPI (gone; read in
an archive, as of 2021-02-01). For the program icon on Linux: https://specifications.freedesktop.org/desktop-entry/latest/,
https://specifications.freedesktop.org/icon-theme/latest/, https://specifications.freedesktop.org/basedir/latest/ and
https://wayland.app/protocols/xdg-shell

## Summary

The main window is the frame every other part of the IDE lives in: a title area, the menu strip, one toolbar row,
the dock area (the document well in the middle, tool window panes around it, auto-hidden tool window tabs along the
edges) and the status bar. This spec records the layout of one capture of the whole window, maximized, with a
solution open, a code document open and the tool window pane that holds Solution Explorer docked on the right. The
menu strip and its menus are in [menu-bar.md](menu-bar.md); docking behavior is in [docking.md](docking.md); colors
are in [../theme/dark.md](../theme/dark.md).

Example names below (SampleSolution, Customer.cs) stand in for whatever is open.

## Requirements

### Overall layout

- **MAINWIN-001** — From top to bottom the window shows: the title area, the menu strip, one toolbar row (two during a debugging session, MAINWIN-052), the dock
  area, a strip of auto-hidden tool window tabs, and the status bar. All of them span the full window width, except
  that the dock area leaves room on the right for a vertical strip of auto-hidden tabs (MAINWIN-020).
- **MAINWIN-002** — All of the frame (title area, menu strip, toolbar row, the gaps between panes, the auto-hide
  strips) shares one plain background color, the same as the tool window background (THEMEDARK-001). Only the status
  bar has a different fill (THEMEDARK-047).
- **MAINWIN-003** — At a window of 1920 × 1040 image pixels, the vertical bands are: title and menu row 34 px, toolbar
  row 24 px, a 13 px gap, the dock area 914 px, the bottom auto-hide strip 31 px, the status bar 24 px. When the
  window is resized, only the dock area changes height (inferred).

### Title area

- **MAINWIN-004** — Rustide uses the platform's native title bar (operator's decision). The title bar itself (window
  title, window icon, minimize, maximize and close) is drawn by the operating system and is not specified here. The
  window title names the open solution and the product, for example "SampleSolution - Rustide" (inferred; the
  product draws its own title area, so no native title text is visible in the capture).
- **MAINWIN-005** — In the capture, the product merges its title bar and its menu strip into one 34 px row. Left to
  right it holds: the product logo, the menu strip, a thin vertical separator, a Search button, a solution name
  badge, empty space, an account picture, and the three window buttons (minimize, maximize, close). In Rustide, the
  row directly under the native title bar holds the same items from the menu strip to the solution name badge, in
  the same order and with the same spacing; the window buttons stay in the native title bar.
- **MAINWIN-006** — The product logo (16 × 20 px area at the far left, 12 px from the window edge) is a third-party
  mark. Rustide shows its own icon there or omits it; with the native title bar the window icon already appears in
  the title bar, so Rustide starts the row with the menu strip (inferred).
- **MAINWIN-037** — **Program icon** (operator, 2026-12-18): Rustide has its own icon, a purple half gear read as a
  letter R: a vertical bar on the left, where the gear is split, running from tooth tip to tooth tip, and a
  semicircular ring to its right with four teeth spread over the arc, every stroke and tooth the same width. It
  appears wherever the operating system shows a program's icon: the native title bar (MAINWIN-004), the taskbar, the
  window switcher, and both executable files: the desktop app's and the command-line app's (operator, 2026-12-18). The icon is our own drawing (AGENTS.md rule 16), made in several
  sizes so it stays legible from 16 px up.
- **MAINWIN-051** — **Size and place of the main window** are kept over a restart, and whether it was maximized
  (decision, 2026-12-19). The first start opens it maximized. A window that was minimized at the end opens as it was
  before that. DOCK-051 to DOCK-054 hold for it too, and Reset Window Layout does not change it. Full screen is not kept:
  the window opens as it was before. Its place is taken note of only while it is neither maximized nor full screen
  (decision, 2026-12-20).
- **MAINWIN-050** — **The program icon on Linux** (operator, 2026-12-19: the desktop showed a placeholder; revised,
  operator, 2026-12-20: Rustide itself adds what the desktop needs on its first start, and nobody runs a script to see an
  icon). Everything below without a name is a decision of 2026-12-24.
  - **Every window names the program** `rustide` to the desktop: the main window, dialogs, floating windows and the dock
    guides. On X11 they bring the icon with them too.
  - **What is written**: under Wayland a desktop finds the icon by that name, in the entry `rustide.desktop` of the
    application menu. So Rustide writes `applications/rustide.desktop` and `icons/hicolor/<size>x<size>/apps/rustide.png`,
    in each size that the program icon is exported in, into the user's own data folder: `$XDG_DATA_HOME`, or
    `~/.local/share` when that is not set, empty or relative. Nothing is written anywhere else.
  - **When**: at each start with a window, in the background, once the settings are read. The main window does not wait for
    it. It is written when it is missing, when the entry starts a Rustide in another place because the folder was moved,
    or when the icon is another one. When all is right, nothing is written. Each file is written as a whole or not at all,
    the icons before the entry.
  - **When not**: by root; when one of the system's data folders (`$XDG_DATA_DIRS`, or `/usr/local/share` and `/usr/share`)
    has an entry for Rustide; without a window, by `rustide-cli` or in tests; when the icons are not beside the program;
    and when a desktop could not start the program, because its path has an equals sign, a control character or no valid
    UTF-8 (the first is a rule of the desktop entry specification).
  - **Never over the files of others**: the entry has the line `X-Rustide-Icons`, which marks it as Rustide's and says
    which icons belong to it. An entry without that line is left as it is, and then no icon is written either. An icon of
    that name that is not Rustide's stays, and the other sizes are written. Who wants an entry of their own deletes the
    line; a comment in the file says so.
  - **At once**: caches of icons have to look at the date of the folder `hicolor` again, but only every five seconds (icon
    theme specification), so that date is renewed too. After something was written, every open window gives its name to the
    desktop anew, once at once and once after six seconds. Whether a desktop shows the icon on the very first start is up
    to it.
  - **Taking it away**: the command `tools.show-in-application-menu`, a row with a check mark in the Tools menu, there only
    on Linux and with a window. While it is checked, Rustide keeps the entry up to date. Choosing it then deletes the
    entry and the icons that are Rustide's, and Rustide does not write them again until it is chosen again. This is the
    setting `application-menu.keeps-entry`, on at first. The status bar says how it went. An agent can neither run the
    command nor change the setting, whatever is allowed, because it writes outside of the solution (ADR 0006).
  - A failure at the start is logged and changes nothing else.
- **MAINWIN-038** — **No console window** (operator, 2026-12-18): starting the desktop app opens only its main window.
  No console or terminal window opens with it, and none opens for the background processes it starts, such as the
  language host.
- **MAINWIN-007** — The account picture near the right end of the row is out of scope; Rustide leaves it out.
- **MAINWIN-008** — After the last top-level menu ("Help") comes a 1 px vertical separator line, 20 px tall,
  vertically centered in the row, about 16 px after the end of the "Help" label.
- **MAINWIN-009** — After the separator, about 15 px further, sits a Search button: a magnifier glyph, the label
  "Search", and a small downward arrow, with no box around them at rest. It opens the command search (the search
  itself is not specified here).
- **MAINWIN-010** — About 22 px after the Search button sits the solution name badge: the open solution's name in
  near-white text on a filled gray rectangle with square corners, 24 px tall, with 8 px of padding left and right of
  the text, vertically centered in the row. With no solution open the badge is not shown (inferred).

### Toolbar row

- **MAINWIN-011** — Below the menu strip is a single toolbar row, 24 px tall, but for MAINWIN-052. It begins at the left with a grip: three
  columns of single-pixel dots, 2 px apart, with dots every 4 px vertically and the middle column offset by 2 px,
  about 17 px tall, starting 12 px from the window edge.
- **MAINWIN-052** — A second toolbar row, as tall as the first and with a grip of its own, stands below it while a feature has controls
  for it, and the dock area is that much less tall (observed during a debugging session). Its state is `shell.second-toolbar`.
- **MAINWIN-012** — Toolbar buttons are 22 px wide and 24 px tall with a 16 px glyph in the middle. A button with a
  drop-down part shows a small downward arrow (6 px wide) right after its glyph. Groups of buttons are divided by a
  1 px separator line, 20 px tall. Disabled buttons show their glyph in a dark gray (THEMEDARK-043). Toggled-on buttons
  use the checked style (THEMEDARK-007).
- **MAINWIN-013** — The toolbar's groups, left to right, as captured: navigate backward (with drop-down) and navigate
  forward; separator; new item (with drop-down), open, save, save all; separator; undo (with drop-down), redo (with
  drop-down); separator; the solution configuration drop-down (showing "Debug", 65 px wide) and the solution platform
  drop-down (showing "Any CPU", 110 px wide); a launch profile button (gear glyph plus label, with drop-down); the start
  button (green filled triangle plus the label "Start", with drop-down); start without debugging (green outlined
  triangle); a hot reload button (flame glyph, disabled, with drop-down); a restart-style button (circular arrow, with
  drop-down); then further groups of editor-related buttons (comment and uncomment, previous and next location,
  two toggles, bookmarks), and at the very end a toolbar options glyph (a short line over a small downward triangle).
  For milestone work, Rustide's toolbar MAY show fewer buttons; those it shows follow this order and style.
  *Revised (operator, 2026-12-18):* the button called "new item" here is New Project; see MAINWIN-044.
- **MAINWIN-014** — The toolbar's drop-down boxes (configuration, platform) are 22 px tall, filled, with a 1 px
  border, the current value in near-white text 3 px from the left edge and a small downward arrow 4 px from the right
  edge. A drop-down with nothing to show is drawn with a darker fill and border (THEMEDARK-042).
- **MAINWIN-015** — At the right end of the toolbar row the capture shows a third-party assistant badge (logo and
  name) and a person glyph. These are third-party marks; Rustide omits them.
- **MAINWIN-039** — The toolbar's first group, Navigate Backward and Navigate Forward, its glyphs, tooltips, history
  list and behavior are specified in [navigation-history.md](navigation-history.md) (NAVHIST-001 to NAVHIST-016). Its
  first button starts 3 px after the grip's last column of dots (capture, 2026-12-18).

The requirements below were measured on the Navigate Backward button (captures, 2026-12-18: at rest, with the pointer
over it and its tooltip open, and with its drop-down list open). They hold for every toolbar button of the same kind
(inferred), so the toolbar draws all its buttons the same way.

- **MAINWIN-040** — **Split button.** A button whose glyph runs a command and whose small arrow opens a list is a split
  button: a glyph part 22 px wide, then a drop-down part 10 px wide holding the 6 px arrow (capture). At rest neither
  part has a fill or border (capture). While the pointer is over either part, the whole button, both parts, gets the
  hover fill and a 1 px border, 24 px tall, the full height of the toolbar row, with a 1 px divider line between the
  two parts, running from just under the top border to just above the bottom border (capture with the pointer over
  the glyph part; the same look over the arrow part is inferred). Colors: THEMEDARK-103.
- **MAINWIN-041** — **Drop-down open.** While a toolbar button's list is open, the button, both parts as one box with
  no divider, has the menu fill and a 1 px border on its top, left and right sides; the list hangs from it, the list's
  top border running along the button's bottom edge, and the list's left border 1 px right of the button's left edge
  (capture). The list is the menu control (CTXMENU-001 to CTXMENU-008). Colors: THEMEDARK-104.
- **MAINWIN-042** — **Tooltip.** After the pointer rests on an enabled or disabled toolbar button for a moment, a
  tooltip appears under it: one line of text, the command's label and, when it has one, its shortcut in parentheses,
  for example "Navigate Backward (Ctrl+-)" (capture; the pattern matches SETOOL-005). The tooltip is a light box with a
  1 px gray border and dark text, 25 px tall including the border at 100% display scaling, with 7 px between its inner
  edges and the text on the left and right, and its top 4 px below the button, whose bottom is the toolbar row's bottom
  in the main toolbar (capture; colors THEMEDARK-105; in a tool window's taller toolbar row it is measured from the
  button too, inferred). Where on the button the pointer rests does not change how far down it opens (inferred). Its
  left edge is near the pointer (capture: 5 px right of the button's left edge; that it follows the pointer is
  inferred). It disappears when the pointer leaves the button or presses it, and a press also keeps a tooltip that is
  still waiting from appearing; after a press it comes back only once the pointer has left the button and rested on it
  again (inferred). The pause is the operating
  system's hover time where it has one, otherwise about half a second; tooltips for disabled buttons are inferred.
- **MAINWIN-043** — **Ordinary button under the pointer.** An enabled button without a drop-down part takes the hover
  fill and 1 px border of MAINWIN-040 over its 22 × 24 px, without a divider (inferred from the split button). A
  disabled button does not change under the pointer (inferred; capture: the disabled Navigate Forward next to the
  hovered Navigate Backward is unchanged).
- **MAINWIN-052** — **Pressed and checked buttons.** While the mouse button is held down on an enabled button, it has the look
  of THEMEDARK-124. A checked button has that of THEMEDARK-007, and under the pointer that of THEMEDARK-125. In a button with
  an arrow the checked box is around the glyph part only, not the arrow; under the pointer and pressed there is one box around
  both parts, with the line of MAINWIN-040 between them, also when the arrow runs no command of its own. While its list is
  open, a checked button looks as MAINWIN-041 says (decision). Observed 2026-12-23 on the Solution Explorer's toolbar; it
  holds for every toolbar, as MAINWIN-040 to MAINWIN-043 do (decision).
- **MAINWIN-044** — The toolbar's second group, New Project, Open File, Save Selected Items and Save All, is specified
  in [file-commands.md](file-commands.md) (FILECMD-001 to FILECMD-041). Its New Project button, captured with its list
  open (2026-12-18), has the same size and open look as Navigate Backward, which confirms MAINWIN-041 for a second
  button.

- **MAINWIN-045** — The toolbar's third group, Undo and Redo, both split buttons, is specified in
  [undo-redo.md](undo-redo.md) (UNDOREDO-001 to UNDOREDO-071). Its buttons have the sizes of MAINWIN-040 (capture).
  Their lists are not plain menus: they select several rows at once and have a count line at the bottom (UNDOREDO-020
  to UNDOREDO-029). A disabled split button's drop-down arrow is drawn in dark gray like its glyph (capture;
  THEMEDARK-141).

### Dock area

- **MAINWIN-016** — The dock area starts 13 px below the toolbar row. Its left edge is 6 px in from the window edge.
- **MAINWIN-017** — The document well fills the dock area left of the tool window pane: in the capture it spans
  1429 px of the 1920 px window width (about 74%), from the top of the dock area down to the bottom auto-hide strip.
  It has a document tab strip along its top (MAINWIN-022 to MAINWIN-028) and a 1 px border on its left, right and
  bottom sides (THEMEDARK-008 color).
- **MAINWIN-018** — Between the document well and the tool window pane is a 6 px gap of frame background (the
  splitter).
- **MAINWIN-019** — The tool window pane on the right holds Solution Explorer, tabbed with "Git Changes" and
  "Notifications" (tab strip at the bottom of the pane, as in DOCK-005). It is 448 px wide including its borders
  (about 23% of the window width), and runs from the top of the dock area to the bottom auto-hide strip (914 px).
  This is Rustide's default position and size for Solution Explorer: docked on the right, the full height of the
  dock area, about 23% of the window width (inferred as a default; the capture shows the operator's arrangement).
- **MAINWIN-020** — Between the tool window pane and the window's right edge is a 31 px vertical strip of
  auto-hidden tool window tabs. In the capture it holds one tab, "Properties", at its top.
- **MAINWIN-021** — When a tool window pane is not the active one, its title bar has no grip
  dots: it shows only the title in a dimmer gray (THEMEDARK-039) and the three title bar buttons (window position menu,
  pin, close). The pane's top border is the ordinary 1 px border color.

### Document tab strip

- **MAINWIN-022** — The document tab strip is 22 px tall, including a 2 px line along its bottom that spans the full
  width of the document well. That line has the active document tab's color.
- **MAINWIN-023** — Tabs run left to right from the left edge of the well, with a 4 px gap between them. Each tab is
  as wide as its label plus about 8 px on the left and room on the right for two small buttons (about 43 px after the
  label), so tabs do not change width when their buttons appear (inferred).
- **MAINWIN-024** — The active document tab is filled with its tab color, with black label text, and shows two
  buttons after its label: a pin (a pushpin lying on its side) and a close cross, both black. It runs from the top of
  the strip down into the bottom line. *Revised (2026-12-24):* not while a tool window has the focus (DOCWELL-010).
- **MAINWIN-025** — An inactive document tab starts 1 px lower than the active one. It shows, at its left, a 4 px
  vertical stripe in its tab color running the full height of the strip, then a 1 px gap, then a dark gray fill
  (THEMEDARK-038) with the label in a dimmer gray. It shows no buttons at rest.
- **MAINWIN-026** — Tab colors are assigned by the kind of file; in the capture every tab has the same teal color, all
  tabs being C# files (capture; DOCWELL-013).
- **MAINWIN-027** — A document with unsaved changes has a "*" after its name in the tab label, for example
  "Customer.cs*".
- **MAINWIN-028** — At the right end of the document tab strip are two glyph buttons: a tab list menu (a short
  horizontal bar over a small downward triangle) and a small gear for tab well options (inferred). *Revised
  (2026-12-24):* the bar is there only while a document has no tab in the strip (DOCWELL-015).

### Document area

- **MAINWIN-029** — Below the tab strip, the document well shows the active document. A code document has a dark
  editor surface (THEMEDARK-046) that is slightly darker than the frame. The editor's own parts (navigation bar,
  margins, scroll bars, zoom box, caret position readout) are not specified here.
- **MAINWIN-030** — With no document open, the document well shows the frame background color and nothing else
  (inferred).

### Bottom auto-hide strip

- **MAINWIN-031** — Below the dock area is a 31 px strip of auto-hidden tool window tabs, starting at the left edge of
  the document well. In the capture, left to right: "Error List", "Task List", "Find Symbol Results", a find results
  window titled with its search text (for example `Find "Customer"`), a tool window added by an installed
  extension, "Output", "Call Hierarchy".
- **MAINWIN-032** — Each auto-hidden tab is its label in a dimmer gray, with a 6 px bar along the window edge side
  exactly as wide as the label. On the bottom strip, the label sits about 9 px below the top of the strip and the bar
  runs along the strip's bottom edge, with 12 px between tabs. On the right strip, the label is turned a quarter turn
  clockwise to read top to bottom, with the tops of the letters toward the window edge, and the bar runs along the
  window's right edge, as long as the label, with 12 px between tabs there too (DOCK-012, DOCK-039, DOCK-040).

### Status bar

- **MAINWIN-033** — The status bar is 24 px tall and spans the full window width, filled with a mid gray
  (THEMEDARK-047). Its text is near-white.
- **MAINWIN-034** — At its left, 4 px from the window edge, is a 16 px glyph (a small framed box), and 8 px after it
  the status text, which reads "Ready" when the IDE is idle.
- **MAINWIN-046** — **The text never moves anything.** It begins at its fixed place and may fill the room up to 16 px
  before the first item at its right, in whatever part of the bar that is. A longer text is cut off at its end with
  "...", and the whole text shows as a tooltip (decision; looks and timing of MAINWIN-042). No item's place depends on
  the text, its length or its changes (operator, 2026-12-19). Items that belong to the text stand not after it, but as
  MAINWIN-047 says.
- **MAINWIN-047** — **The place for what runs**, such as a build, is between the text and the items of MAINWIN-035,
  close to them. It is the same for every feature. In the product a progress bar of 100 px stands there, 15 px after it
  a glyph of 14 px, and 89 px later the first repository item (observed on the operator's capture of a build). In
  Rustide (decision, except where the operator is named):
  - Its right end keeps a gap to the first item at the right: 88 px in a window at least 1,200 px wide, 8 px in a
    narrower one. Without items at the right it keeps that gap to the right end of the bar.
  - **It is set when something appears there, and then held.** While items at the right change their width, come or go,
    nothing in this place moves; the gap takes it up (operator, 2026-12-19: nothing may shift). Only when less than 8 px
    would be left, everything here moves to the left as far as needed, and does not go back while something runs.
  - Changing the window's width sets the place anew; it goes with the right edge of the window.
  - When it appears or goes, text and items at the right stay where they are. Only a long text is cut off earlier.
  - If a second thing runs at the same time, it stands at the left of the first, so the first does not move. When the
    first ends, the second stays where it is.
  - These gaps, and that of MAINWIN-046, are between the items' boxes, which include the room around their contents.
- **MAINWIN-048** — **Narrow windows** (decision). First the text is cut off, down to 160 px, enough for the beginning
  of a build's text with its numbers and time. Then whole items leave, the least important first, whatever part they
  stand in: what informs all the time, then the progress of what runs, then what stops it. Only when nothing more can
  leave, the text gets less than 160 px. The 160 px are kept free for a short text too, since otherwise the text would
  decide which items leave (MAINWIN-046). In a crowded wide window the gap of 88 px shrinks to 8 px before the text gets
  less than 160 px. While two things run, the text can get up to 80 px less than that, because the first one does not
  move (MAINWIN-047; decision, 2026-12-19).
- **MAINWIN-049** (Windows stage 1, others stage 2) — **Progress on the taskbar button.** What stands in the place of
  MAINWIN-047 with a progress bar can show the same progress on the main window's button in the taskbar (operator,
  2026-12-19, for the build), so that it is seen while the user works in another program. There is one way to do this
  for all features. What the system can show:

  | System | What it offers | Source |
  |---|---|---|
  | Windows | a share that fills the button from the left, in the normal, the error (red) or the paused (yellow) state; a moving band without a share; nothing | documented by Microsoft |
  | Linux | a share from 0 to 1 that can be shown or hidden, and a mark that the program wants attention, for desktops with the launcher interface that Ubuntu published. It belongs to no common desktop specification, and its authors call the messages beneath their library not stable | the published description, now only in web archives |
  | macOS | nothing ready-made; a program may draw the content of its icon in the Dock itself | documented by Apple |

  - **The colors are the system's.** On Windows the normal state is green (observed by the operator).
  - **Windows**: all of it. If the system's taskbar is started anew, the progress is shown again (the system says when
    the button exists, documented).
  - **Linux** (decision): the share only. An error ends the share and sets the mark for attention instead. Only the
    published messages are used, not the library, which is under the LGPL and must not be linked (AGENTS.md rule 17).
    That the messages are not stable costs at most the display.
  - **macOS** (decision): a thin bar that Rustide draws over the lower edge of its icon, in the colors of THEMEDARK-219,
    red for an error. No badge.
  - **Where a system or desktop offers nothing, or refuses, nothing is shown** and nothing is reported, since the status
    bar shows the same (decision).
  - If several things run, the one that began first is shown (decision). Windows itself chooses between several windows
    of Rustide that share one button: an error comes before a share, and of two shares the smaller one (documented).
  - What was last asked of the system is in the main window's state, as nothing, without a share, or a share with normal
    or error, so that tests and agents can read it without a taskbar (AGENTS.md rules 45 and 61).
- **MAINWIN-035** — At its right, right-aligned, the capture shows repository items, each a 16 px glyph, a value and,
  for most, a small upward triangle that opens a menu: outgoing and incoming commit counts (shown as "99+ / 0"),
  the count of changed files (pencil glyph), the current branch name (branch glyph), and the repository name
  (repository glyph). Groups are about 24 to 30 px apart. These items appear only when the solution is in a source
  control repository (inferred).
- **MAINWIN-036** — The rightmost status bar item is a notifications bell, 6 px from the right edge, with a small
  pink count badge on it when there are unread notifications. While MCP is on, Rustide's own MCP glyph stands left of
  it (MCPOPTIONS-016 in [../options/mcp-page.md](../options/mcp-page.md); operator, 2026-12-18).

## Measurements

The capture is 1920 × 1040 image pixels: a maximized window on a 1920 × 1080 screen with a 40 px taskbar, which
points to 100% display scaling (inferred). Colors are single-pixel samples (System.Drawing GetPixel) of the PNG.

| Item | Value | How measured |
|---|---|---|
| Title and menu row | y 0–33 (34 px) | pixel columns |
| Menu strip first item box | starts at x 34 | pixel row |
| Separator after "Help" | x 690, y 5–24, 1 px | pixel column |
| Search button | glyph x 706–718, label x 725–759, arrow x 765–770 | pixel extents |
| Solution name badge | x 792–849, y 4–27; text inset 8 px each side | pixel row and column |
| Account picture | 20 × 20 px, at x 1743 | pixel extents |
| Window buttons (product's own) | glyph centers 46 px apart, last at x 1892–1901 | pixel extents |
| Toolbar row | y 34–57 (24 px) | checked button border rows |
| Toolbar grip | dots at x 12, 14, 16; y 37–53; every 4 px, middle column offset 2 px | pixel columns |
| Toolbar separator | 1 px, y 36–55 | pixel column |
| Toolbar button pitch | 22 px (save at x 146, save all at x 168) | glyph positions |
| Checked button | 22 × 24 px including a 1 px border | pixel row and column |
| Split button under the pointer (Navigate Backward) | x 20–54 (35 × 24 px) including a 1 px border; divider at x 43; glyph part 22 px and drop-down part 10 px inside the border | pixel row and column, 2026-12-18 capture |
| Split button with its list open | same box, no divider; the list's top border on the button's bottom row (y 57), its left border at x 21 | pixel row and column, 2026-12-18 capture |
| Toolbar tooltip | 158 × 25 px for "Navigate Backward (Ctrl+-)", including a 1 px border; top at y 62, 4 px below the toolbar row; text ink 7 px from the inner left and right edges, capitals 9 px tall, their tops 7 px below the inner top edge | pixel row and column, 2026-12-18 capture |
| Undo and Redo split buttons | x 194–228 and x 229–263 (35 px each), between separators at x 189 and x 267 | glyph and arrow extents |
| Configuration drop-down | x 275–339, y 35–56 (65 × 22 px) | pixel row and column |
| Platform drop-down | x 346–455 (110 px wide), 6 px after the configuration box | pixel row |
| Disabled empty drop-down | x 785–864 (80 px) | pixel row |
| Gap below the toolbar | y 58–70 (13 px) | pixel column |
| Dock area | y 71–984 | pixel columns |
| Document well | x 6–1434 including borders | pixel rows |
| Splitter gap | x 1435–1440 (6 px) | pixel row |
| Tool window pane | x 1441–1888 (448 px) including borders; top border y 71 | pixel row and column |
| Right auto-hide strip | x 1889–1919; label x 1896–1907; bar x 1914–1919; tab y 71–123 | pixel extents |
| Document tab strip | y 71–92; bottom line y 91–92 | pixel column |
| Active document tab | x 7–190; label starts x 15; pin glyph x 158–165; close x 176–185 | pixel extents |
| Inactive tab stripe | 4 px (x 195–198), 1 px gap, fill from x 200; fill rows y 72–90 | pixel row and column |
| Gap between document tabs | 4 px | pixel row |
| Inactive tab widths | 168 to 184 px for labels of 14 to 26 characters | pixel rows |
| Tab strip end buttons | x 1406–1413 and x 1423–1432 | pixel extents |
| Bottom auto-hide strip | y 985–1015; labels y 994–1005; bars y 1010–1015 (6 px); gaps 12 px | pixel extents |
| Status bar | y 1016–1039 (24 px) | pixel column |
| Status glyph and "Ready" | glyph x 4–19; text x 28–60, y 1023–1034 | pixel extents |
| Status right items | x 1417–1909; notification bell x 1890–1909 | pixel extents |
| Inactive pane title text | x 1446, y 77–89 | pixel extents |
| Progress bar during a build | x 1199–1298, 100 px; 15 px tall, 4 px below the status bar's top; 1 px border at the top, right and bottom of the part that is not filled | pixel runs, operator's capture of 2026-12-19, 1920 px wide |
| Glyph after it | x 1314–1327 | the same |
| First item at the right in that capture | x 1417 | the same |

## Edge cases

- No solution open: the solution name badge and the repository items in the status bar are not shown (inferred).
- No document open: the document well shows only its background (inferred), and the document tab strip is empty.
- A long solution name in the badge: not observed; Rustide truncates it with an ellipsis (inferred).

## Out of scope

- The native title bar's own look; window buttons; the account picture and account features.
- The command search behind the Search button.
- The code editor and the diff view, including the editor's navigation bar, margins and zoom box (see
  [../editor/text-editor.md](../editor/text-editor.md) and [document-well.md](document-well.md)).
- Git Changes, Notifications and the other tool windows' content; Solution Explorer content is in
  `specs/solution-explorer/`.
- The behavior of each toolbar button (Navigate Backward and Navigate Forward are in
  [navigation-history.md](navigation-history.md); New Project, Open File and the save buttons are in
  [file-commands.md](file-commands.md); Undo and Redo are in [undo-redo.md](undo-redo.md)).
- Tab coloring settings, tab pinning and tab overflow.

Not visible in the captures: the main window at sizes other than maximized; the menu row with a native title bar;
document tab hover states. The status bar during a build is in MAINWIN-047 and BUILD-053.
