# Docking tool windows

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (DOCK-033), and 2026-12-19, from an operator-provided capture of a floating
"Find and Replace" window while it is dragged
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated
2026-10-30, including its published screenshot of the Auto Hide menu item);
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/application-patterns-for-visual-studio
(page dated 2026-04-24, including its published screenshots of tool window states and of the Window menu)

## Summary

Tool windows such as Solution Explorer live in panes around the document area. They can be docked to a side, grouped
as tabs, floated as separate windows, docked as a tab among the documents, or auto-hidden to a tab on the window edge.
A user drags a tool window by its title bar and drops it on a dock guide to move it, or uses the window position menu
on its title bar. A closed tool window comes back from the View menu ([menu-bar.md](menu-bar.md), MENUBAR-026). This
spec records what the captures and the public documentation show: the docked and floating title bars, the tab strip
of a tab group, auto-hidden tabs, the window position menu, the dock guides and drop preview during a drag, closing
and reopening, and resetting the layout. Timings and some interactions are still to be observed; see the open
questions.

## Requirements

### Docked tool window

- **DOCK-001** — A docked tool window has a one-pixel border in a subtle gray around its pane.
- **DOCK-002** — Its title bar shows, from left to right: the window's title, a band of small dots filling the free
  space (a grip pattern), and three buttons: the window position menu (a small downward-pointing filled triangle), a
  pin that switches auto-hide, and close (a cross). The pin shows the state (operator, 2026-12-19): **upright while the
  window is docked**, and **lying on its side while it is auto-hidden** and only slid into view (DOCK-034).
- **DOCK-003** — The active tool window's title bar has a two-pixel accent-colored line along its top edge. Only the
  active tool window has it (DOCK-018).
- **DOCK-004** — Shift+Esc closes the active tool window, and Alt+- (Alt and minus) opens its window position menu
  (public documentation). Alt+F7 moves between tool windows (public documentation).

### Tab group

- **DOCK-005** — When several tool windows share one pane, a strip of tabs runs along the bottom of the pane, one tab
  per window, labeled with the window's title (for example "Solution Explorer", "Git Changes", "Notifications").
  Tabs are as wide as their label plus 5 px padding on each side and left-aligned. The strip starts at the pane's left
  border, has the pane's fill, and is 20 px high including its lines; unselected tabs carry no side border of their own
  (operator capture, 2026-12-21). A 1 px line in the pane border color runs over the top of every unselected tab and
  continues to the right edge past the last tab (operator capture, 2026-12-21).
- **DOCK-006** — The selected tab is a proper tab header joined to the pane's content: there is no line at its top, and
  it is outlined by 1 px lines along its left and right sides and its bottom in the pane border color, also when it is
  the first tab (operator capture, 2026-12-21). Unselected tabs sit below the one-pixel line that separates them from
  the content. A docked pane with a tab strip has no bottom border of its own below the tabs: there is no horizontal
  line under the unselected tabs, only the selected tab's bottom line, and the pane's left and right borders end at the
  top of the strip, so no side lines run beside the tabs (operator capture, 2026-12-21).
- **DOCK-007** — The selected tab's label is near-white; unselected labels are a dimmer gray.
- **DOCK-008** — The tab group shows the selected window's content; its title bar shows the selected window's title.

### Floating tool window

- **DOCK-009** — A floating tool window is its own window with a one-pixel accent-colored border on all sides.
- **DOCK-010** — Its title bar shows the title, the dot grip pattern, and three buttons: the window position menu
  (downward triangle), maximize (a square with a thick top edge), and close (a cross). It has no pin.
- **DOCK-011** — Below the title bar, a floating Solution Explorer shows the same toolbar, search box and tree as when
  docked.

### Auto-hidden tool window

- **DOCK-012** — An auto-hidden tool window shows as a tab along the edge of the main window it is hidden to. On the
  right edge, the tabs sit in a 31 px wide vertical strip between the dock area and the window's right edge
  (MAINWIN-020). Each tab's label is turned a quarter turn clockwise, so it reads top to bottom: the tops of the
  letters face the window's outer edge and the baseline faces the document well. The label is the window's title
  only (for example "Properties"), in the dimmer gray of unselected labels (THEMEDARK-040), in the same font and size
  as the horizontal labels of the bottom strip. The tab shows no icon, no close button and no pin.
- **DOCK-039** — An auto-hidden tab has no fill and no border of its own: it is drawn on the strip, which has the
  frame background (THEMEDARK-036). The only mark of the tab is a 6 px bar along the strip's outer side, the side
  toward the main window's edge (on the bottom strip, toward the status bar; MAINWIN-032), in a gray a little
  lighter than the strip (THEMEDARK-040). The bar is exactly as long as the label, and the label lies between the
  strip's inner edge and the bar: on the right strip, 7 px of strip from the inner edge to the label's line, the
  label line 12 px across (from the bottom of descenders to the top of capitals), then 6 px of strip, then the bar.
- **DOCK-040** — Several tabs on one edge are stacked along it, starting at the top of the strip on the right edge
  (the left end on the bottom edge, MAINWIN-031), each as long as its label, with 12 px of bare strip (no bar)
  between one tab and the next. Every tab looks the same at rest: the capture of four tabs shows the same label gray
  and the same bar for each. Tabs of the windows of one tab group are not set apart from other tabs: the gap is
  12 px whether or not the neighbors came from the same group.
- **DOCK-041** — When a tab group is auto-hidden, each of its windows gets its own tab, in the order of the group's
  tab strip. In the capture, after Solution Explorer's group (Solution Explorer, Git Changes, Notifications) was
  auto-hidden on the right, the right strip shows, top to bottom, "Properties", "Solution Explorer", "Git Changes",
  "Notifications". That a newly hidden group's tabs come after the tabs already on that edge is inferred from this
  one capture, where "Properties" was already auto-hidden there (MAINWIN-020).
- **DOCK-042** — While the tool window pane on one side is auto-hidden, the room it had goes to its neighbor: in the
  capture, with the right-hand group auto-hidden, the document well reaches the right auto-hide strip. Its 1 px right
  border (MAINWIN-017) lies directly against the strip, with no splitter gap between them.

### Dragging and dock guides

- **DOCK-013** — While a tool window is dragged, a cross of dock targets appears centered over the pane under the
  pointer. The cross has nine square targets: one in the center and two on each of the four arms (an inner and an
  outer target), all on a dark plate (observed, also for a floating window dragged over the document area).
- **DOCK-014** — Each target shows a glyph of a small window that says where the dragged window would go:
  - center: a whole window with a title strip (join the pane as a tab);
  - inner targets: a window split in two by a dotted line near its middle, the half on that side being the new one (split
    the pane);
  - outer targets: a narrow window with a small arrow pointing outward (dock along that side, outside the pane's
    group).
- **DOCK-056** — **Targets over the document area** (the nine targets observed, what they do decision, 2026-12-19). The outer
  ones dock the window beside the document area, as a pane on that side that takes 30% of it. The center makes it a tab among the documents
  (DOCK-024), and the inner ones would split the document area, so they count as not implemented as long as those two
  are: they are drawn in the not-implemented red (AGENTS.md rule 30), they have no drop preview, and a drop on one says
  in the status bar that it is not implemented and changes nothing: a docked window stays docked, and one that floats stays
  where it was dropped.
- **DOCK-015** — At the same time, four single edge targets appear at the four edges of the area that holds the panes,
  below the toolbars and between the strips of hidden windows, each centered along its edge, with a
  narrow-window-and-arrow glyph pointing to that edge (dock along the main window's edge). *Corrected (2026-12-19):* it
  said the edges of the main window (observed).
- **DOCK-058** — **Little room** (decision, 2026-12-19). The cross stays where it is while the pointer is on its plate, also
  where the plate reaches beyond its pane, so that each of its targets can be reached. Where the plate covers an edge
  target, the cross is on top and gets the drop.
- **DOCK-016** — While the pointer is over a target, a drop preview shows the area the window would take: a rectangle
  filled with the accent color, semi-transparent, with a gray border, drawn over the IDE. In the capture, hovering the
  right edge target showed the preview over the right part of the main window, full height.
- **DOCK-017** — The dragged window stays visible while it is dragged (observed).

### Inactive title bar and splitters

- **DOCK-018** — A docked tool window that is not the active one has no accent line and no grip dots on its title
  bar: only its title, in a dimmer gray, and its three buttons. The pane's top border is the ordinary border color.
  This is the same observation as MAINWIN-021 (main window capture, with the keyboard focus in a document).
- **DOCK-019** — Between a tool window pane and its neighbor (the document well or another pane) is a 6 px gap of
  frame background, the splitter (MAINWIN-018). Tool windows can be resized (public documentation); that the user
  resizes them by dragging this gap is inferred.

### Window position menu

- **DOCK-020** — Clicking the window position button (the downward triangle, DOCK-002) opens a drop-down menu just
  below the button, its left edge a little left of the button. While the menu is open the button is drawn inverted:
  a light filled square with the triangle in a dark color. The menu has the look of a context menu
  ([context-menu.md](context-menu.md)). (Published documentation screenshot, Dark theme.)
- **DOCK-021** — For a docked tool window, the window position menu holds, in this order and with no separators:
  "Float"; "Dock", disabled because the window is already docked; "Dock as Tabbed Document"; "Auto Hide"; "Close",
  with a cross icon and the shortcut "Shift+Esc". Only Close has an icon. (Published documentation screenshot.)
- **DOCK-022** — Right-clicking a tool window's title bar, or its tab in a tab group, opens a menu with that window's
  docking, floating and hiding commands (public documentation). That it is the same menu as DOCK-021 is inferred.
  Alt+- opens the window position menu from the keyboard (DOCK-004).
- **DOCK-023** — **Float** takes the window out of the main window's layout and shows it as a floating window
  (DOCK-009). **Dock** puts a floating window back at its most recent docked place (the meaning of the two commands
  follows from their labels and from DOCK-029; inferred). A window that floats by default, such as "Find and Replace",
  and was never docked goes into the group of Solution Explorer, as its last tab (decision, 2026-12-19). Reset Window Layout closes such
  a window, and it floats again when it is opened the next time (decision, 2026-12-19).
- **DOCK-024** — **Dock as Tabbed Document** moves the tool window into the document well, where it shows as a tab
  among the documents and gets the well's room (public documentation: some tool windows, large ones in particular,
  can be docked as tabbed windows in the editor area).
- **DOCK-025** — **Close**, the close button (DOCK-002) and Shift+Esc close the tool window. To get it back, the user
  chooses it in the View menu or presses its shortcut (public documentation; MENUBAR-026). A tool window of which
  there is only ever one, such as Solution Explorer, is hidden rather than destroyed (public documentation: single
  instance tool windows are hidden and shown). Choosing a View menu row for a tool window that is already shown makes
  it the active window (inferred). Whether the close button closes the other open windows of the tab group too is a
  setting: OPTENV-022.

### Dragging, double-click and floating

- **DOCK-026** — A tool window is dragged by its title bar; a document by its tab (public documentation). Dragging
  shows the dock guides (DOCK-013 to DOCK-016; the targets observed, also for a window that floats already); releasing
  over a guide docks the window in the shaded area (public documentation).
- **DOCK-057** — **One window at a time.** Dragging the title bar of a docked tab group takes out only the window in view;
  the others stay docked (operator, 2026-12-19).
- **DOCK-027** — Holding Ctrl while dragging moves the window without docking it at a guide (public documentation).
- **DOCK-043** — A tool window dropped away from every dock target floats where it was dropped, in its own window, at
  the size its pane had (operator, 2026-12-17).
  On a computer with several monitors that is the monitor on which it was dropped. The state `shell.docking` names the
  monitor of a floating group, and `window.float` takes a `monitor` and refuses one that is not there (decision,
  2026-12-20).
- **DOCK-028** — A floating window can hold a whole tab group: the floating window then shows the group's tab strip
  along its bottom, as when docked (DOCK-005), and its title bar names the selected window (capture: a floating group
  of Solution Explorer, Git Changes and Notifications).
- **DOCK-029** — Ctrl + double-click on a tool window's title bar, or on a tab, switches the window between floating
  and its most recent docked place. Nothing else in the layout changes (public documentation).
- **DOCK-030** — While a tool window group is floating or being dragged, the room it had in the main window is given
  to its neighbor: in the capture, with the right-hand group floating, the document well reaches the right edge of
  the main window.
- **DOCK-031** — By default a floating tool window belongs to the main window: it is minimized with it, stays in
  front of it while the IDE is active, and has no taskbar button of its own (public documentation). A floating window
  may be moved to another monitor (public documentation).
- **DOCK-055** — **Dragging a floating window** by its title bar (DOCK-026, observed for the guides) (decision, 2026-12-19,
  except where marked):
  - The system moves the window, so that it feels as every other window does and goes to screen edges and other monitors
    in the usual ways. Rustide follows that move. The guides and the drop preview show as soon as the pointer is over the
    main window, they can be seen although the dragged window lies over it, and they go with the end of the drag.
  - Releasing over a guide docks all windows of the floating window there, in their order and with the same one in view
    (DOCK-028). Anywhere else the window stays where it was dropped.
  - While Ctrl is held there are no guides, and nothing docks (DOCK-027), also when it is pressed or released on the way.
    Esc ends the drag: the window goes back to where it was, and nothing docks.
  - While another window covers the main window under the pointer, no guides show and nothing docks. A tab that was closed
    in the floating window stays closed when the window docks.
  - A floating window is not docked into another floating one yet.
  - Where the desktop does not tell a program where its windows and the pointer are, as under Wayland, no guides show.
    The window position menu (DOCK-021) and Ctrl + double-click (DOCK-029) do the same there.

### Auto-hide

- **DOCK-032** — Clicking the pin (DOCK-002) or choosing **Auto Hide** auto-hides the tool window: it slides out of
  the way when the user works in another window, and its name shows as a tab on the edge of the main window it was
  docked to (DOCK-012, MAINWIN-032) (public documentation). A window docked on the right gets its tab on the right
  strip (capture: the right-hand group, DOCK-041), a window docked along the bottom on the bottom strip (inferred).
  How the tab looks and where it goes among the other tabs is in DOCK-039 to DOCK-041; what happens to the freed
  room is in DOCK-042.
- **DOCK-033** — **Showing an auto-hidden window.** Clicking its tab slides the window into view and gives it the focus
  (public documentation). So does giving it the focus by other means, such as its shortcut or the View menu. When it
  loses the focus, it slides out of view again (public documentation). Clicking the tab of the window that is already
  slid into view slides it back in, collapsing it; a click on another auto-hide tab shows that other window instead
  (operator, 2026-12-22). A press on an auto-hide tab is not a click outside the slid-out window, and it moves the
  focus nowhere, so the window that is out keeps the focus and stays out until the click is handled; otherwise the
  window would slide back on the press and the click would show it again (operator, 2026-12-22: in the main window the
  second click showed the window again with a flicker).
  - Moving or resting the pointer over the tab shows nothing. This is the setting
    `docking.show-auto-hidden-windows-on-hover` (options page, "Show auto-hidden windows on mouse over"), **off by
    default** (operator, 2026-12-18), which agents may change.
  - On, moving the pointer onto the tab does the same as a click (public documentation), the focus included (decision).
- **DOCK-034** — While an auto-hidden window is slid into view, its pin docks it again, so that it stays visible
  (public documentation: the slid-out window can be pinned to stay fully visible). Until then its title bar shows the
  pin lying on its side (DOCK-002), and afterwards the upright one.
- **DOCK-048** — **A window slid into view is alone in its pane**: it has its title bar and its content, and no tabs at
  the bottom, also when it was hidden together with the others of its tab group. Their names are on the edge of the main
  window already (DOCK-041), right beside it, and the user changes between them there (operator, 2026-12-19). When the
  group is docked again, its tabs are back, with the window that was in view selected.
- **DOCK-060** — **Resizing a window slid into view** (operator, 2026-12-23: the resize pointer showed at the edge of a
  docked window at the bottom, and not at that of one that is not pinned). A window slid into view is resized like a
  docked one (DOCK-019). Beside its inner edge, the one toward the documents, lies a splitter as wide as the one beside a
  docked pane, with the same pointer over it: the one for resizing up and down where the window is at the bottom or top
  edge of the main window, and the one for resizing left and right where it is at the left or right edge. Dragging the
  splitter moves the inner edge with the pointer, so that the window grows or shrinks; its other edges stay.
  - The splitter is not drawn, and the documents show through it (decision, until open question 21 is answered). A
    press on it is not a click outside the window: the window stays in view and keeps the focus.
  - The size is a share of the width or height of the area that holds the panes, at least 5% and at most 95% of it, as
    for a splitter between panes. It belongs to the hidden tab group: each of its windows slides into view at that size
    from then on (DOCK-048). Until the user resizes it, a window slides into view at the size it had so far.
  - The size is not kept with the layout (DOCK-049): it lasts until Rustide exits, and Reset Window Layout (DOCK-036)
    forgets it. Whether it is to be kept is open question 22.
  - Esc during the drag ends it, and the window keeps the size it has by then, like a splitter (DOCK-059).
  - The command is `window.resize-slid-out-window` with the share. Without a window slid into view it refuses and says
    so. Agents can run it too, as it changes nothing but a size on the screen. The state `shell.docking` gives the share
    as `slidOutShare`, which is empty while no window is slid into view or the one that is has not been resized.

### First place and title

- **DOCK-046** — **A window whose first place is beside another one** (decision, 2026-12-19), such as Git Changes beside
  Solution Explorer, becomes the tab behind it, and the other one stays in front. What counts is where the other one is
  docked at that moment, not where it was at first. If it is docked nowhere, because it floats, is auto-hidden or does
  not exist, the window gets a pane of its own at the right. In which order the two are registered makes no difference. A
  floating window that is docked for the first time goes to the same place, but it is the one in front, since the user
  is working with it.
- **DOCK-047** — **A title can change** while the window is open, for example with the text that was searched. The title
  bar shows the whole title; the tab and the name on the window's edge keep the short one, so that they do not change
  their width (decision, 2026-12-19). A window that is named after what it shows changes its short title too
  (`DockingService::set_tab_title`): its tab in a tab strip and its name on the window's edge then show the new short
  title and take the width that it needs, and the state `shell.docking` lists it as `tabTitle`. The title bar's title is
  set on its own, so a window that wants both to change sets both (decision, 2026-12-22, for the window with the
  results of Go To Implementation, GODEF-004, whose tab reads `'<symbol>' implementations` in the operator's capture).

### Layout persistence and reset

- **DOCK-035** — The IDE keeps the user's window layout: a tool window docked somewhere else is docked in the same
  place the next time the IDE starts (public documentation, which says the customized position, size and behavior of
  windows are retained). That floating, auto-hidden and closed states are kept as well is inferred from that wording.
- **DOCK-049** — **What is kept** (decision, 2026-12-19). The places of DOCK-035, the last docked place of each window
  (DOCK-023, DOCK-029), and the order and the selected tab of a group. Sizes of docked windows are kept as shares of the
  main window, places and sizes of floating ones in logical pixels. Which window is active and which one is slid into
  view is not kept. The layout belongs to the user, not to a solution. A change is written half a second after the last
  one, and before the exit if it is still due (EXITING-013).
  - The file is `window-layout.json` (ADR 0008). Only a different content is a change: the focus, a window that slides in
    or out, and what is taken back within the half second write nothing (decision, 2026-12-20).
  - Floating windows that close together with Rustide count as open (decision, 2026-12-20).
- **DOCK-050** — **Windows that came or went** (decision). A tool window that no longer exists is left out, and comes
  back to its place if it exists again. One that the stored layout does not know stays closed if it is closed by
  default, becomes a tab behind another one where DOCK-046 says so, and is otherwise auto-hidden at its default edge, so
  that something new never takes room away (BUILDBASE-002). That holds too where DOCK-046 would give it a pane of its own,
  because the window that it belongs beside is docked nowhere. Where that one is docked but closed, the new one is hidden
  at the edge of its group. Several new ones for the bottom share one hidden group, in
  the order of their places, also when the user has docked others there (decision, 2026-12-20).
- **DOCK-051** — **Monitors** (decision). A floating window whose title bar cannot be reached, because a monitor is gone
  or smaller, opens on the nearest monitor and shrinks to fit. Its stored place stays until the user moves it, so it is
  back once the monitor is. A title bar can be reached when its whole height and at least 64 px of its width are in the
  part of one monitor that windows can use; otherwise the window moves the shortest way until it is wholly inside the
  nearest monitor (decision, 2026-12-20). Where the desktop does not let a program choose places, as on Wayland, only sizes are kept.
- **DOCK-052** — **Files that do not fit** (decision). A damaged or impossible layout is set aside, and Rustide starts
  with the default one. A file of a newer version of Rustide is neither used nor changed nor set aside. If the layout
  cannot be read or written, Rustide goes on with the one in memory. Each of these is logged once. Impossible is a window
  in two places, no document area or two, a share or size that is missing or not above zero, a split with fewer than two
  children, an unknown kind of node, and a floating group without windows. One such part sets the whole file aside. A
  selected window that is not in its group is no such case: the first one is shown (decision, 2026-12-20).
- **DOCK-053** — **Several Rustides** (decision). The layout that was changed last counts. One in which nothing was
  changed writes nothing, also not when it closes. A Rustide without a window neither reads nor writes the layout.
- **DOCK-054** — **Start and agents** (decision). The layout is read while Rustide starts and never holds up the window
  by more than half a second; if it takes longer, the default one is shown, and the stored one stays for the next start
  unless the user changes something. What an agent does to the windows is kept like what the user does; that needs no
  permission, since Reset Window Layout takes it back. Where the user changes something before the file was read, only
  that section of it is replaced (ADR 0008; decision, 2026-12-20). Agents cannot open the file itself (MCPOPTIONS-054).
- **DOCK-036** — **Window > Reset Window Layout** returns every window to the default layout: each window moves to
  its default place, windows that are closed in the default layout close, and windows that are open in the default
  layout open (public documentation). Rustide's default layout has Solution Explorer docked on the right
  (MAINWIN-019). It also forgets the last docked places and the places of windows that no longer exist, and no window is
  hidden afterwards because it is new (decision, 2026-12-20). It is kept like any other change, does not ask first, and leaves the main window and dialogs as they are
  (decision).
- **DOCK-037** — The Window menu holds window management commands that act on the active window: Float, Dock, Dock
  as Tabbed Document, Auto Hide, Hide, Pin Tab, then Auto Hide All, Close All Documents and Reset Window Layout
  (public documentation; the published screenshot is of an older version in a light theme, so the current Window
  menu is still to be captured, see open questions).

### Keyboard

- **DOCK-038** — Shift+Alt+F7 moves to the previous tool window, the reverse of Alt+F7 (DOCK-004). Esc moves the
  focus to the active document window (public documentation).
- **DOCK-059** — **Esc in a tool window in detail** (decision, 2026-12-20). What is open or going on in the tool window has Esc
  first, one thing with each press: a menu or list, a drag, a running operation, the text of a search box, a box such as
  that of Quick Find, and whatever else the spec of that window says. Only then Esc goes to the active document, with its
  caret and selection as they were. From a floating window the main window becomes the active one, and a window that has
  slid out slides back (DOCK-033). The tool window stays open and keeps its selection. Without a document Esc does nothing, and the
  command refuses and says why. Esc in the window with results does not stop a search that still runs, which has a command
  of its own. Esc during a drag ends it, and the tool window stays where it was, docked or floating.
  Every tool window has this from the shell and does nothing for it. The command is `window.go-to-active-document`; agents
  can run it too, as it changes nothing but the focus.
- **DOCK-044** — **When what has the focus goes away** (decision, 2026-12-19): a tool window that is closed, slides back or whose
  floating window closes, and the last document, too. The focus then goes to the active document, otherwise to the main
  window, so that every shortcut works at once. When nothing had the focus before, nothing takes it.
- **DOCK-045** — **Shortcuts work in floating windows** as in the main window, for every command that is not bound to one
  place such as the editor's text (decision, 2026-12-19).

## Icons

| Glyph | Metaphor and dominant colors |
|---|---|
| Window position menu | A small light gray filled triangle pointing down. |
| Pin | A light gray pushpin, standing vertically. |
| Close | A light gray diagonal cross. |
| Maximize (floating) | A light gray square outline with a thicker top edge. |
| Dock target, center | A gray outline of a window with a title strip. |
| Dock target, inner (split) | A gray square split by a dotted line, on the target's side. |
| Dock target, outer and edge | A narrow gray window outline with a small arrow pointing outward. |
| Window position button, menu open | A light filled square with the small triangle pointing down in a dark color. |
| Close (window position menu) | A light gray diagonal cross, thin strokes. |

## Measurements

Display scaling of the captures is unknown; sizes are image pixels as measured. Colors are single-pixel samples of
the PNG captures. The auto-hide capture is a 157 × 306 px crop of the right edge of the main window; its label line
and its offsets from the strip edge match the main window capture pixel for pixel, so it is taken to be at the same
scale (100%, MAINWIN measurements; inferred).

| Item | Value | How measured |
|---|---|---|
| Docked pane border, Dark | #3D3D3D, 1 px | pixel sample |
| Active accent line, Dark | #7160E8, 2 px tall, full title bar width | pixel sample |
| Floating window border, Dark | #7160E8, 1 px | pixel sample |
| Title bar height (accent line to the toolbar) | about 18 px | pixel column |
| Title text inset from the left border | about 5 px | pixel row |
| Title text, Dark | near-white, brightest sample #FAFAFA | pixel sample |
| Grip dots, Dark | #666666, single pixels 4 px apart, in three staggered rows 2 px apart | pixel rows |
| Title bar button glyphs, Dark | #D6D6D6 | pixel sample |
| Title bar button pitch | about 16 px between glyph centers | glyph positions |
| Tab strip height | about 20 px | separator line to selected tab bottom line |
| Tab strip lines, Dark | #3D3D3D, 1 px | pixel sample |
| Selected tab label, Dark | near-white, brightest sample #FAFAFA | pixel sample |
| Unselected tab label, Dark | about #B2B2B2 | pixel sample |
| Gap between tab labels | about 11 px: 5 px padding on each side and the 1 px border between them | label extents |
| Dock target size | 32 × 32 px including a 1 px border | pixel row and column |
| Gap between dock targets in the cross | 4 px | pixel row |
| Cross plate margin around the targets | 4 px | pixel row |
| Whole cross | 184 × 184 px | pixel row and column |
| Dock target fill, Dark | #202020 | pixel sample |
| Dock target border, Dark | #353535 | pixel sample |
| Dock target glyph, Dark | #A0A0A0 | pixel sample |
| Cross plate fill and border, Dark | #1E1E1E, border #333333 | pixel sample |
| Edge target border and plate border, Dark | #343434 and #2D2D2D | pixel sample |
| Edge target distance from the edge of the area that holds the panes | plate 4 px, its target 8 px (corrected 2026-12-19; before: about 15 px from the main window edge) | pixel runs, the right side calculated |
| Where the cross stands | its middle is exactly the middle of the whole pane with its border; for the document area that includes the tab row and the row below the text | pixel row and column, capture of a dragged floating window |
| Cross plate shape | each arm is 40 px wide; the four inner corners are cut off by a diagonal of about 9 px; the plate has square outer corners, the targets slightly rounded ones | enlarged capture |
| Cross, opacity, Dark | the plate lets about 40% of what is below shine through, a target on it about 12%; over plain background the plate measures #1F1F1F | samples over the green of a highlighted name (#406F11 becomes #2D3F1A; #487719 under a target becomes #252A1F); shares calculated |
| Glyph of the center and the inner targets | 24 × 24 px, 1 px outline, 3 px title strip, 4 px from the outer edge of the target; inner ones with a line of single pixels, every second one, in the middle (1 px nearer to the side of the target) | pixel rows and columns |
| Glyph of the outer and the edge targets | window of 12 × 24 px (left, right) or 24 × 12 px (top, bottom) with a 3 px title strip, at the outer side of the target; an arrow of 4 × 8 px on its inner side, pointing outward | pixel rows and columns |
| Edge target size | plate 40 × 40 px, on it one target of 32 × 32 px, both including a 1 px border | pixel row and column |
| Edge target place | plate 4 px inside the outer border of the area that holds the panes (below the toolbars, above the strip of hidden windows at the bottom), centered along the sides of that area | pixel rows and columns; the right side is calculated, the capture is cut there |
| Edge target, opacity, Dark | the plate lets about 60% of what is below shine through, the target on it about 30%; over plain background #1F1F1F | samples over a #333333 margin (#2B2B2B and #252525) and a #2AA0A4 line (#234648 under the target); shares calculated |
| Dragged floating window, Dark | opaque, fill #1F1F1F, border 1 px #7160E8 on all sides; title bar as when it is not dragged (DOCK-010) | pixel rows and columns |
| Shadow of the dragged window, Dark | over #1E1E1E from #171717 to #1D1D1D, 16 px wide on the right and 17 px below; from #191919 to #1D1D1D, 12 px on the left and 11 px above | pixel rows and columns |
| Drop preview, Dark | over a #1E1E1E background it measures #3F386F; estimated as the accent color at roughly 35–40% opacity | pixel samples over two known backgrounds |
| Drop preview border, Dark | #3F3F3F to #404040, about 5 px | pixel row |
| Splitter between panes, Dark | 6 px of frame background (MAINWIN-018, main window capture) | pixel row |
| Window position menu | menu fill #2E2E2E, border #424242 then #383838, as other menus; no separator between its five rows | pixel column of the published documentation screenshot (its display scale is not 100%, so sizes are not taken from it) |
| Right auto-hide strip, Dark | 31 px wide (main window capture, MAINWIN-020); fill #1F1F1F, the frame background | pixel row; pixel sample |
| Auto-hide tab label line, right strip | 12 px across: descenders reach 7 px from the strip's inner edge, the baseline is 9 px in, lowercase tops 16 px in, capitals and ascenders 18 px in | pixel rows of the auto-hide capture, matching the main window capture (label x 1896–1907 in a strip starting at x 1889) |
| Auto-hide tab label, Dark | #B2B2B2 core, with subpixel color fringes; the same for all four tabs | pixel sample |
| Auto-hide tab bar, Dark | #383838, 6 px across at the outer edge (5 px visible in the auto-hide capture, which is cut 1 px before the window edge; 6 px in the main window capture); 6 px of strip between the label's capitals and the bar | pixel rows |
| Auto-hide tab length | equal to the label: "Solution Explorer" 90 px, "Git Changes" 64 px | pixel columns |
| Gap between auto-hide tabs | 12 px of bare strip on the right edge, the same as on the bottom edge (MAINWIN-032) | pixel columns |
| Document well border next to the right strip | #3D3D3D, 1 px, directly against the strip, no gap | pixel row |

## Edge cases

- The window position menu of a docked window shows Dock disabled (DOCK-021). The menu of a floating window was not
  observed.
- Reopening a closed tool window from the View menu: where it reappears was not observed (open question 14).

## Out of scope

- Document tabs and the document well (backlog), beyond the empty area docking needs and DOCK-024.
- Saved window layouts other than Reset Window Layout (backlog): Save Window Layout, Apply Window Layout, Manage
  Window Layouts and their Ctrl+Alt+1 to 0 shortcuts; layouts roaming between computers.
- The setting that chooses whether floating windows belong to the main window (DOCK-031 records only the default).
- Several instances of one tool window (Window > New Window, New Solution Explorer View).
- Auto-visible tool windows that appear by themselves when related UI gains focus.

## Open questions

1. Answered by the main window capture: only the active tool window has the accent line; see DOCK-018 (and
   MAINWIN-021).
2. Partly answered by a published documentation screenshot: the menu of a docked window, DOCK-020 and DOCK-021.
   Still open: the menu of a floating window, of an auto-hidden window, and of a window docked as a tabbed document.
   Please capture each open, in the product, at 100% display scaling, so sizes can be measured.
3. Partly answered: tool windows drag by the title bar (DOCK-026). Still open: how far must the pointer move before a
   drag starts? Dragging the title bar of a docked group drags only the window in view (DOCK-057).
4. How does a dock target look while the pointer is over it? (In the capture the hovered target was under the drop
   preview.)
5. Answered by the operator: it floats where it was dropped (DOCK-043).
6. Partly answered: Ctrl + double-click toggles floating and docked (DOCK-029). Still open: what does a plain
   double-click on a docked or floating title bar do?
7. When dropped on an edge or outer target, how big is the new pane (fixed size, half, or the window's previous size)?
8. Partly answered: clicking the tab brings the window into view, hovering only if the user wants it, and losing focus
   hides it again (DOCK-032, DOCK-033). Still open: how long after the pointer rests on the tab does it slide out, how
   long after focus leaves does it hide, and is there an animation? Please record a short video.
9. Partly answered: 6 px gap of frame background (DOCK-019). Still open: the pointer shape over a splitter, whether it
   highlights, and the minimum pane size.
10. Tab overflow: what happens when a tab group has more tabs than fit?
11. Answered by the public documentation: the layout is kept across restarts (DOCK-035).
12. Partly answered: what Reset Window Layout does (DOCK-036). Still open: does it ask for confirmation? Please
    capture any prompt.
13. Is there a focus border or other mark when a tool window has keyboard focus, beyond the accent line?
14. When a closed tool window is shown again from the View menu, does it come back where it was before it was closed
    (docked, floating or auto-hidden, same size)? Please close Solution Explorer while it is floating, reopen it from
    the View menu, and capture the result; then the same while it is auto-hidden.
15. Please capture the current Window menu open: the published screenshot behind DOCK-037 is of an older version.
    It lists both "Hide" (Window menu) and "Close" (window position menu, DOCK-021); is that still so?
16. Partly answered: in the auto-hide capture, the whole right-hand group (Solution Explorer, Git Changes,
    Notifications) shows as tabs on the right edge (DOCK-041), which again points to the whole group being hidden.
    Still open: was that one Auto Hide or pin click on the group, with the default settings, or three separate ones?
    Please auto-hide one window of a group with default settings and capture the result.
17. How does an auto-hidden tab look when the pointer is over it, and while its window is slid into view (the bar
    color, the label color, any fill)? Please capture both, at 100% display scaling.
18. On the left edge, which way does the label turn: does it also read top to bottom, or bottom to top? Is there a
    top auto-hide strip, and how does it look? Please auto-hide a window docked on the left and capture the edge.
19. Is the order of tabs on an edge the order in which windows were hidden (DOCK-041 infers that), or a fixed order?
    When a window is pinned back and later hidden again, where does its tab go?
20. When an edge has no auto-hidden windows, does its strip disappear and give its 31 px to the dock area? When the
    tabs are longer than the edge, what happens (clipping, scrolling, an overflow button)?
21. Does the slid-out window cover the document well from the edge of the strip, and how wide or tall is it (its
    docked size)? Please capture an auto-hidden window slid into view. Is there a gap of frame background at its inner
    edge, as beside a docked pane (DOCK-019)? DOCK-060 has a splitter there that is not drawn.
    **Observed 2026-12-23** (Visual Studio 2022, window of 1920 × 1040 px, maximized, 100% display scale, dark theme;
    the layout was the operator's: seven tool windows hidden as one group on the bottom strip, among them Output and
    the Error List, and the Solution Explorer docked at the right over the full height; captures in
    `plan/inspiration/observer-2026-12-23/`):
    - **Where it stands.** The window slid into view lies directly above the strip of tabs: the strip takes y 991 to
      1015, the window's lower border line is y 990. It is as wide as the main window less its side margins of 6 px:
      border lines at x 6 and x 1913, so 1908 px of 1920. It therefore covers the lower part of the document well
      *and* the lower part of the Solution Explorer docked at the right, which docked again it does not: docked, the
      same group lies below the documents only (x 6 to 1459). Capture 2026-12-23-17-57-23.png (slid into view) and
      2026-12-23-18-01-05.png (docked).
    - **How tall.** Not its docked height. Output slid into view 224 px high (border lines at y 767 and y 990); the
      group docked is 287 px high (y 703 to 989). Each window of the hidden group had a height of its own: the Error
      List 297 px (y 694 to 990), a window of search results about 412 px. Captures 2026-12-23-17-57-23.png and
      2026-12-23-18-00-28.png.
    - **The gap.** Yes, but half as high as beside a docked pane: above the window's upper border line (1 px, #3D3D3D)
      lies a strip 3 px high (y 764 to 766) in the frame background (#1F1F1F), as wide as the window (x 6 to 1913). It
      is drawn over the documents and the Solution Explorer; nothing shows through it. Below the border line follows
      the accent line of the window with the focus (2 px, #7160E8) and then the title bar. Beside the docked pane the
      gap is 6 px (y 697 to 702 between the border lines of the documents and of the pane).
    - **The pointer.** Moved over the upper edge one pixel at a time, at x 300, 1000 and 1700: the up-and-down resize
      shape over y 764 to 767, which is 4 px: the 3 px of the strip and the border line. One row higher it has the
      shape of what lies there (the text shape over the editor, the arrow over the Solution Explorer); from the accent
      line on (y 768) it is the arrow. So the zone lies outside the window's content and ends with its border line.
      Beside the docked pane the resize shape showed over y 698 to 702, 5 of the gap's 6 rows.
    - **Pressing and dragging.** Resting the pointer on the strip changes nothing. While the button is held on it, the
      strip turns black-grey (#0F0F0F), and it is back to #1F1F1F on release; a press without a move changes nothing
      else, and the window stays in view with the focus. During a drag the window is **not** resized as the pointer
      moves: a line 3 px high and as wide as the window follows the pointer, half-transparent black over what lies
      below it (the editor's #1E1E1E shows as #0F0F0F through it, text stays readable), while the window and its strip
      stay where they were; on release the window takes the new height. Dragged 165 px upward, the window was 389 px
      high afterwards (y 602 to 990). The gap beside the docked pane darkens the same way while pressed. Captures
      2026-12-23-17-58-07.png (pointer on the strip), 2026-12-23-17-58-08.png (pressed), 2026-12-23-17-58-56.png
      (during the drag) and 2026-12-23-17-58-58.png (after the release).
    *Differs from DOCK-060* in four things: the splitter is drawn (the strip above), where DOCK-060 leaves it out and
    lets the documents show through; it is 3 px high with a zone of 4 px for the pointer, not as high as the gap
    beside a docked pane; the drag shows a line and resizes on release, where DOCK-060 moves the inner edge with the
    pointer; and the height belongs to each window, not to the hidden group (see also answer 22). What matches: a
    press on the strip is not a click outside the window.
    Seen on the way, for questions 16 and 19: one click on the pin of the window slid into view docked the whole
    group, all seven windows as tabs with that window in view (DOCK-048 says so), and one click on the pin of the
    docked window hid all seven again; the tabs on the strip stood in the order of the group's tabs both times. The
    operator's settings were in use and the option that governs this was not looked at. Capture
    2026-12-23-18-01-05.png (docked) and 2026-12-23-18-02-11.png (hidden again).
22. Is the size that the user gives a window slid into view (DOCK-060) kept across restarts, like the sizes of docked
    windows (DOCK-049)? Is it a size of its own, as DOCK-060 has it, or the size that the window has when it is docked
    again?
    **Observed 2026-12-23** (same window and layout as in answer 21):
    - **Kept while the program runs.** Output, given a height of 389 px by a drag, slid away on a click into the
      editor and came back 389 px high on a click on its tab. Captures 2026-12-23-17-59-47.png (slid away) and
      2026-12-23-17-59-50.png.
    - **A size of its own, for each window.** The Error List, a window of the same hidden group, still slid into view
      297 px high after Output had been resized (2026-12-23-18-00-28.png). Pinned, the group was docked 287 px high:
      neither Output's 389 px nor the 224 px it had before (2026-12-23-18-01-05.png). Hidden again by the pin, Output
      slid into view 389 px high and the Error List 297 px high (2026-12-23-18-02-24.png and
      2026-12-23-18-02-28.png). So docking takes nothing from the slid-out height and gives nothing to it; whether
      resizing the docked pane changes it was not tried.
    - **Kept across a restart.** Output was given 489 px (y 502 to 990, 2026-12-23-18-02-43.png), the program was
      closed by File > Exit and started again with the same solution: Output slid into view 489 px high, and the
      Error List 297 px high. Captures 2026-12-23-18-06-01.png and 2026-12-23-18-06-05.png. A window of search results
      that had been in the hidden group was not there any more after the restart; the other six tabs stood in their
      order.
    - **Kept with a saved layout.** A layout had been saved by Window > Save Window Layout while Output's height was
      224 px. Applied by Window > Apply Window Layout after all of the above, it brought the 224 px back; the Error
      List, never resized, still had its 297 px. Capture 2026-12-23-18-18-31.png. Applying asks first, in a small
      dialog with OK, Cancel and a box to tick for not being asked again, whether the current layout may be given up;
      afterwards the status bar says that the layout was applied.
    *Differs from DOCK-060*, in which the size belongs to the hidden tab group, lasts only until the program exits and
    is not kept with the layout (DOCK-049).
