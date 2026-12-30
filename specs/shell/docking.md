# Docking tool windows

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (DOCK-033), and 2026-12-19, from an operator-provided capture of a floating
"Find and Replace" window while it is dragged; revised by an agent session, 2026-12-24, from the observations of
2026-12-23 that answer the open questions, and on the same day from the operator's report on KDE Plasma under Wayland
(DOCK-070)
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated
2026-10-30, including its published screenshot of the Auto Hide menu item);
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/application-patterns-for-visual-studio
(page dated 2026-04-24, including its published screenshots of tool window states and of the Window menu)

## Summary

Tool windows such as Solution Explorer live in panes around the document area. They can be docked to a side, grouped
as tabs, floated as separate windows (or, where the desktop keeps the places of windows to itself, as panels inside the
main window, DOCK-070), docked as a tab among the documents, or auto-hidden to a tab on the window edge.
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
- **DOCK-003** — The active tool window's title bar has the grip dots and its title in near-white (DOCK-018). *Revised
  (operator, 2026-12-24):* it has no accent-colored line along its top edge, as the product has; the border of the pane
  is all there is. The room of the line, two pixels, stays empty.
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
  it is outlined by 1 px lines along its left and right sides in the pane border color, also when it is the first tab
  (operator capture, 2026-12-21). The line along its bottom has the accent color (DOCK-073). Unselected tabs sit below the one-pixel line that separates them from
  the content. A docked pane with a tab strip has no bottom border of its own below the tabs: there is no horizontal
  line under the unselected tabs, only the selected tab's bottom line, and the pane's left and right borders end at the
  top of the strip, so no side lines run beside the tabs (operator capture, 2026-12-21).
- **DOCK-007** — The selected tab's label is near-white; unselected labels are a dimmer gray.
- **DOCK-008** — The tab group shows the selected window's content; its title bar shows the selected window's title.

### Floating tool window

- **DOCK-009** — A floating tool window is its own window with a one-pixel accent-colored border on all sides. Under
  Wayland it is a panel with the same border inside the main window (DOCK-070).
- **DOCK-010** — Its title bar shows the title, the dot grip pattern, and three buttons: the window position menu
  (downward triangle), maximize (a square with a thick top edge), and close (a cross). It has no pin. Where floating
  groups are panels, one more button at the left of maximize makes the panel a window of the desktop, or that window a
  panel again (DOCK-071).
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

- **DOCK-018** — A docked tool window that is not the active one has no grip dots on its title
  bar: only its title, in a dimmer gray, and its three buttons. The pane's top border is the ordinary border color.
  This is the same observation as MAINWIN-021 (main window capture, with the keyboard focus in a document).
- **DOCK-072** — **Which tool window is the active one** (reported by the operator 2026-12-24: at the bottom, nothing
  showed which window was the active one; decision, except where a source is named). It is the tool window that the user
  works in, wherever it is: docked, slid into view or floating. The look of the document tabs and the navigation history
  go by the same.
  - The user goes to it with a click on its tab, with either mouse button on its title bar or anywhere in its content,
    also on a control that has the keyboard focus for itself or keeps the press to itself, or with a command or a menu
    row that shows it. The right button does so before its menu opens. A button of a toolbar that leaves the keyboard
    focus where it is (SETOOL-018) leaves this as it is too (decision).
  - It stays the active one while a menu, a list or a drop-down is open that gives the focus back (observed for the menus
    of the menu bar, DOCK-061).
  - At most one tool window is active, in all windows of Rustide together, and none while the user works in a document.
  - Its tab in a tab group shows nothing of that: only the title bar changes (observed, answer 13). Which tab is the
    selected one is DOCK-073.
- **DOCK-073** — **Which of the tabs is shown** (asked for by the operator, 2026-12-24; in the captures all lines are
  gray). The line of a tab has the accent color (THEMEDARK-003) instead of gray while its window is the one in view:
  - of the names on the edge of the main window (DOCK-012), the bar of the window that is slid into view, until it slides
    back; so at most one bar has it;
  - in the tab strip of a pane (DOCK-006), the line under the selected tab, two pixels thick,
    whether or not the user works in that window (decision).
- **DOCK-019** — Between a tool window pane and its neighbor (the document well or another pane) is a 6 px gap of
  frame background, the splitter (MAINWIN-018). The user resizes the two by dragging it, as the splitter beside a window
  slid into view (DOCK-060). *Revised (2026-12-24, observed, answer 9; before, the panes followed the pointer, the
  splitter kept its look, and each of the two kept at least a twentieth of their room):*
  - **The pointer** that says which way the splitter moves shows over its whole width (decision; in the product over all
    but its first pixel). Resting the pointer on it changes nothing. While the button is held on it, it is darker
    (THEMEDARK-540). A press without a move changes nothing.
  - **Dragging** leaves all panes as large as they are. A line as wide and as long as the splitter follows the pointer, a
    shade over what lies below it (THEMEDARK-541). The two panes take their new sizes when the button is released, so
    the documents are laid out once. Esc during the drag ends it, and the panes stay as they are (DOCK-059). So does any
    other change of the layout, such as a pane that an agent closes meanwhile (decision).
  - **The least size** of a pane is 30 px, with its border lines. The line stops there, at both ends. The same holds for
    the documents (decision; how small they can get in the product was not tried). Where a neighbor of the splitter is
    itself split, each pane in it keeps its 30 px (decision). In a smaller main window, and whatever share an agent
    chose, no pane is drawn smaller either, as long as there is room for all (decision).
  - The command is `window.resize-pane`, with the `share` that the pane before the splitter gets of the room of the two.
    Since 30 px can be a small part of a large window, the share can be anything from 0.001 to 0.999, and what is beyond
    counts as the nearer of these (decision; before, 0.05 to 0.95).

### Window position menu

- **DOCK-020** — Clicking the window position button (the downward triangle, DOCK-002) opens a drop-down menu just
  below the button, its left edge a little left of the button. While the menu is open the button is drawn inverted:
  a light filled square with the triangle in a dark color. The menu has the look of a context menu
  ([context-menu.md](context-menu.md)). (Published documentation screenshot, Dark theme.)
- **DOCK-021** — For a docked tool window, the window position menu holds, in this order and with no separators:
  "Float"; "Dock", disabled because the window is already docked; "Dock as Tabbed Document"; "Auto Hide"; "Close",
  with a cross icon and the shortcut "Shift+Esc". Only Close has an icon. (Published documentation screenshot.) Where
  floating groups are panels, "Undock to Window" or "Return to Main Window" follows "Dock" (DOCK-071).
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
  over a guide docks the window in the shaded area (public documentation). The drag by the title bar begins with the fifth
  pixel that the pointer has moved, in any direction; a press with a shorter move drags nothing. *Revised (2026-12-24,
  observed, answer 3, for the horizontal direction; before, it began with the fourth pixel).*
- **DOCK-057** — **One window at a time.** Dragging the title bar of a docked tab group takes out only the window in view;
  the others stay docked (operator, 2026-12-19).
- **DOCK-063** — **Dragging a window out by its tab** (observed 2026-12-23, answer 29). A tab in the tab strip of a docked
  group takes its own window out, whether that is in view or not, and the others stay docked.
  - It comes out when the pointer is more than 20 px away from the row of tabs. That it counts the same beside the row as
    above and below it is a decision. *Revised (asked for by the operator, 2026-12-30; before, nothing happened nearer than
    that and along the row):* until then the drag changes the order of the tabs (DOCK-077). A click selects the tab as
    always.
  - From then on it is like a drag by the title bar (DOCK-026, DOCK-027): the dock targets show, a drop on one docks the
    window there, and Esc ends the drag. As there, the window leaves its place in Rustide only when it is dropped, so that
    the documents are laid out once (decision).
  - Dropped away from every target the window floats at the size its pane had (DOCK-043), with the place of its tab under
    the pointer, so it hangs above the pointer. Its title bar can be out of reach then; Alt+- opens its menu (DOCK-021).
  - When the window was in view, the one whose tab was after its tab is in view in the group now, or the one before it when
    it was the last (decision). The same holds when a window leaves its group in another way: by its title bar, by Float or
    by docking elsewhere (decision).
- **DOCK-074** — **Docking onto the tabs of a pane** (asked for by the operator, 2026-12-30: an undocked panel could not be
  brought back among the tabs it came from except by Dock or Reset Window Layout, while in the product the place that it
  would take shows as soon as the pointer is where the tabs are). While a tool window or a floating group is dragged, the
  row of tabs of a docked pane is a target too, over its whole width. What follows are decisions, except where marked.
  - **What shows** (operator capture 2026-12-30-10-48-30.PNG). With the pointer on the row the drop preview has the shape of a
    page with its tab: the page covers the pane from its title bar down to the row of tabs, and a piece of the size of a
    tab hangs from it in the row, at the place that the tab would take. Both are one area with one outline, in the colors
    of DOCK-016; there is no line between them. The border is about 5 px wide and runs inside the outline, and the piece is as
    high as the row, 19 to 20 px. The preview lies over the dock targets, which can be seen through it. The piece is as
    wide as the tab would be; for a floating group, as wide as all its open tabs together (decision). Once the pointer
    leaves the row, the preview goes. Among documents, whose tabs are at the top, the shape is the other way up
    (operator capture 2026-12-30-10-47-30.PNG).
  - **Which place.** The tab goes before the first tab whose middle is right of the pointer, and behind the last one where
    there is none. The tabs do not move aside during the drag.
  - **Dropped** there, the window joins the pane at that place and is in view. A floating group joins with all its windows, in
    their order and with the same one in view (DOCK-028); closed ones stay closed.
  - **A window that is dragged out of the same pane** can be dropped on the row again. That changes the place of its tab, and
    its own tab does not count when the place is looked for. *Revised (2026-12-30):* this is so for a window that is dragged
    by its title bar. One that is dragged by its tab shows no preview over its own row: its tab is moved along the row again
    (DOCK-077).
  - **Where the row is covered** by a dock target, the target gets the drop, because it is what the user sees. The bare
    plate of the cross covers nothing in this sense.
  - Ctrl and Esc do what they do at the other targets (DOCK-027, DOCK-055), and what covers the main window under the
    pointer keeps the row from being a target, too. It is the same for a floating window of the desktop, for a panel inside
    the main window (DOCK-070) and for a docked window that is dragged by its title bar or its tab (DOCK-026, DOCK-063). A
    window of the desktop that was a panel does not dock by dragging (DOCK-071).
- **DOCK-075** — **A pane without a row of tabs** (decision, 2026-12-30). Where only one window of a pane is open, its title bar
  is the target instead, with the same result: the preview has the same shape, with the row of tabs along the bottom of the
  pane that comes with the second window, and the piece in it behind the tab that the window there would get. The new window becomes the last tab and is in view. The title bar of the window
  that is dragged is no target: a short pull on it floats the window, as before. The title bar of a pane that has a row
  of tabs is none either.
- **DOCK-076** — **Docking onto the tabs by command** (decision, 2026-12-30). `window.dock-tool-window` takes the target
  `group:<number>:tab:<place>`, alone or with `wholeGroup`. The place is the one that the tab has afterwards among the open
  tabs of the group, counted from 0; one beyond them means the last. The state `shell.docking` says as `drag` what a person
  sees while a tool window is dragged: the windows that are dragged (`toolWindows`), the `target` that a drop would go to,
  written as the command takes it, and as `preview` the areas `page` and `tab` in logical pixels of the main window. Each of
  them is `null` where there is none, and so is `drag` while nothing is dragged.
- **DOCK-077** — **Reordering the tabs of tool windows** (asked for by the operator, 2026-12-30: with Git Changes before
  Solution Explorer, dragging a tab did not change that). Dragging a tab along its row changes the order of the tabs while
  the pointer moves. What follows are decisions.
  - **When two tabs change places** is the same as for documents (DOCWELL-025): as soon as the pointer has come onto another
    tab, the dragged one stands in its place, and a wide and a narrow tab do not change to and fro. In the free space behind
    the last tab, the dragged one becomes the last. Every tab is drawn whole in its place, without a gap or a marker.
  - **The drag begins** when the pointer has moved as far as for a document tab. The window of the tab comes into view then,
    and stays in view however the drag ends. A press with a shorter move is a click, which selects the tab.
  - **Released**, the tab stays where it is shown. Esc puts it back (DOCK-059). So does any other change of the tabs of the
    group, such as a window that an agent closes meanwhile, and the drag is over then.
  - **Away from the row.** Up to 20 px from the row, the place along it counts. Farther away, the tab is back at its old place,
    and the window of a docked group is taken out (DOCK-063). When the pointer comes back onto the row itself, the tab is
    moved along it again, except where a dock target covers the row or while Ctrl is held (DOCK-074, DOCK-027). A window
    cannot be taken out of a floating group by its tab yet: there the tab is only back at its place, also when it is
    released.
  - **Where.** In docked groups, in floating windows, and in panels inside the main window (DOCK-070). The names of hidden
    windows on the edge of the main window are not dragged.
  - **The command** is `window.dock-tool-window` with a place in the window's own group as the `target` (DOCK-076); the drag
    runs it when the tab is released. A floating window that is given another place in its own group keeps the docked place
    that "Dock" puts it back to (DOCK-023), and closed windows of the group keep their place among the others. The order is
    kept with the layout (DOCK-049).
  - **The state** `shell.docking` shows the drag as `drag`, too: the window, as `target` the place at which its tab stands
    now, and no `preview`.
- **DOCK-078** — **The upper edge of a floating window** (decision, 2026-12-30). Where the system moves floating windows, only
  the outermost 3 px at the top resize the window, scaled with the display. Everything below them in the title bar moves it,
  and its buttons work over their whole height. Before, the system's border for resizing covered nearly the upper half of the
  bar, where a press resized the window and no dock targets showed. The two upper corners are as large as before. The same
  holds for the window of a floating document (DOCWELL-068), whose title bar the desktop draws, and for a dialog that the
  user can resize.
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
  may be moved to another monitor (public documentation). Under Wayland it cannot leave the main window (DOCK-070),
  unless the user makes it a window of the desktop, which then has a taskbar button (DOCK-071).
- **DOCK-055** — **Dragging a floating window** by its title bar (DOCK-026, observed for the guides) (decision, 2026-12-19,
  except where marked):
  - The system moves the window, so that it feels as every other window does and goes to screen edges and other monitors
    in the usual ways. Rustide follows that move. The guides and the drop preview show as soon as the pointer is over the
    main window, they can be seen although the dragged window lies over it, and they go with the end of the drag.
  - Releasing over a guide docks all windows of the floating window there, in their order and with the same one in view
    (DOCK-028), and so does releasing over the tabs of a pane (DOCK-074, DOCK-075). Anywhere else the window stays where it was dropped.
  - While Ctrl is held there are no guides, and nothing docks (DOCK-027), also when it is pressed or released on the way.
    Esc ends the drag: the window goes back to where it was, and nothing docks.
  - While another window covers the main window under the pointer, no guides show and nothing docks. A tab that was closed
    in the floating window stays closed when the window docks.
  - A floating window is not docked into another floating one yet.
  - Where the system does not tell a program how its windows are moved, no guides show. The window position menu (DOCK-021)
    and Ctrl + double-click (DOCK-029) do the same there. *Revised (reported by the operator 2026-12-24; before, this was
    said of Wayland, too):* under Wayland floating windows are inside the main window, and the guides show (DOCK-070).
- **DOCK-070** — **Floating inside the main window.** *Revised (reported by the operator 2026-12-24: under KDE Plasma with
  Wayland an undocked tool window had a taskbar entry and the title bar of the desktop, showed no guides and could not be
  docked again by dragging).* Where the desktop does not tell a program the places of its windows, as under Wayland, a
  floating group is a **panel inside the main window** instead of a window of the desktop. Everywhere else, floating windows
  are windows of their own as described above. Which of the two it is at first follows from the desktop alone and is no
  option (decision, with all that follows); the user can make a single panel a window of the desktop (DOCK-071):
  - **What it is.** The panel has its own title bar with the buttons of DOCK-010, the border of DOCK-009 and the tabs of
    DOCK-028. The desktop knows nothing of it: it has no taskbar entry and no other frame. Every command does the same as
    for a floating window, and the focus, the shortcuts, Esc and the window position menu work as in a docked one.
  - **Where it lies.** Above everything that belongs to the main window itself: the menu bar, the toolbars, the documents,
    the docked tool windows, the one that is slid into view, and the status bar. Menus, lists, tooltips, dialogs and the
    dock guides lie above it. What is below a panel gets no press and no turn of the wheel there.
  - **Several panels.** The one that was shown or pressed last lies in front. A panel that comes forward by itself (BUILD-050)
    goes in front of the others, but not of the one that the user works in. The order is kept with the layout.
  - **Moving.** The title bar moves it from the fifth pixel on, as in DOCK-026. The guides and the drop preview of DOCK-013 to
    DOCK-016 show meanwhile, and DOCK-055 holds for what a drop, Ctrl and Esc do. Other panels under the pointer change
    nothing: the guides are those of the pane below them. A docked window that is dropped away from every target
    (DOCK-043, DOCK-063) becomes a panel there. A panel is not docked into another one yet, as in DOCK-055.
  - **Resizing.** Its four borders and four corners resize it, and it follows the pointer. Esc gives it its former size back.
    It is at least as high as its title bar with the border lines and at least 100 px wide.
  - **It stays within reach.** The whole title bar is always inside the main window, and the panel is never shown larger than
    the main window; the lower part of a panel can be outside. In a smaller main window it moves inward and shrinks as far as
    needed. Its own place and size do not change by that, and it is back at them as soon as there is room.
  - **It cannot leave the main window**, so it cannot stand on another monitor either. This is the price of being able to
    dock it by dragging. For another monitor, "Undock to Window" makes it a window (DOCK-071).
  - **Places** count in logical pixels from the upper left corner of the main window. `window.float` takes them so, and
    refuses a `monitor`. The command `window.place-floating-tool-window` moves and resizes a panel: `x`, `y`, `width` and
    `height`, each as it is when left out. Agents can run it too, as it changes nothing but a place on the screen. Where
    floating windows are windows of the desktop, it refuses and says so. The state `shell.docking` says as `floatingIn`
    whether floating groups are in the `main-window` or in their `own-windows`.
  - **Layouts** are kept as DOCK-049 says. One that was stored where floating windows are windows of the desktop, or by an
    older version, opens with its panels inside the main window, moved inward as above.
- **DOCK-071** — **A panel as a window of the desktop** (asked for by the operator, 2026-12-24; the details are decisions).
  Where floating groups are panels (DOCK-070), the user can make one a window of the desktop and back, for example to put
  it on a second screen. Where floating groups are windows of the desktop anyway, nothing of this is there.
  - **There.** The title bar of a panel has a button "Undock to Window" at the left of Maximize. It makes the whole group,
    with its tabs, a window of the desktop. The window position menu has the same row after "Dock", also for a docked or
    hidden tool window, which then goes straight to a window of its own, without the other tabs of its group, as with Float.
    A tool window that is dropped away from every target, or floated, is a panel as before.
  - **Back.** In that window the button and the row are called "Return to Main Window". They make the group a panel again,
    at the place and the size that it last had as a panel; a group that never was one gets the place that Float gives.
    "Dock" and docking at an edge work from the window directly.
  - **A proper window.** It has an entry in the taskbar with the title of the tool window in view. It is not kept above the
    main window, can go to another screen, and is moved, maximized, minimized and tiled by the desktop. The smallest size
    is that of a panel. Its title bar is Rustide's own, with the buttons of DOCK-010, and its border is that of DOCK-009;
    the title bar moves it, its four borders and corners resize it, and Maximize maximizes it and gives it its former size
    back. Rustide asks the desktop for no frame. A desktop that draws one all the same shows two title bars; both move the
    window then, and the frame of the desktop resizes it.
  - **No docking by dragging.** The desktop does not tell where the window is, so no guides show while it is dragged. The
    tooltip of "Return to Main Window" says that the group can be docked by dragging again afterwards.
  - **Focus.** The focus and the text field in use go with the group, both ways. A command that shows a tool window in such
    a window brings that window forward, as far as the desktop allows it.
  - **Closing.** Closing the window from the desktop closes all tool windows in it, which their commands open again in a
    window. Nothing closes while a dialog waits for an answer. Closing the main window ends Rustide with all its windows.
  - **Kept** with the layout (DOCK-049) are that the group is a window, its size, and the place it had as a panel. After a
    restart it is a window again, where the desktop puts it. The size while it is maximized is not kept. A layout from an
    older version has panels only. A desktop where floating groups are windows anyway does not use this, but keeps it.
    Reset Window Layout forgets it.
  - **Arrangements** (DOCK-064) keep it, too. A window that both arrangements have with the same tool windows stays open,
    at its place and size, without closing and opening again. A panel in one that is a window in the other changes.
  - **Commands.** `window.undock-to-window` and `window.return-to-main-window` take a `toolWindow`, or act on the one in use,
    as `window.float` does. Agents can run both. Each refuses with the reason where it has nothing to do: where floating
    groups are windows anyway, and for a group that is a window, or is none, already. `window.place-floating-tool-window`
    refuses for such a window. The state `shell.docking` says for each floating group as `shownIn` whether it is a panel in
    the `main-window` or in its `own-window`, and gives the size of the latter as `windowSize`.

### Auto-hide

- **DOCK-032** — Clicking the pin (DOCK-002) or choosing **Auto Hide** auto-hides the tool window: it slides out of
  the way when the user works in another window, and its name shows as a tab on the edge of the main window it was
  docked to (DOCK-012, MAINWIN-032) (public documentation). A window docked on the right gets its tab on the right
  strip (capture: the right-hand group, DOCK-041), a window docked along the bottom on the bottom strip (inferred).
  How the tab looks and where it goes among the other tabs is in DOCK-039 to DOCK-041; what happens to the freed
  room is in DOCK-042.
- **DOCK-033** — **Showing an auto-hidden window.** Clicking its tab slides the window into view and gives it the focus
  (public documentation). So does giving it the focus by other means, such as its shortcut or the View menu. When the
  user goes on in a document or in another tool window, it slides out of view again (public documentation; DOCK-061 has
  the details). Clicking the tab of the window that is already
  slid into view slides it back in, collapsing it; a click on another auto-hide tab shows that other window instead
  (operator, 2026-12-22). A press on an auto-hide tab is not a click outside the slid-out window, and it moves the
  focus nowhere, so the window that is out keeps the focus and stays out until the click is handled; otherwise the
  window would slide back on the press and the click would show it again (operator, 2026-12-22: in the main window the
  second click showed the window again with a flicker).
  - Moving or resting the pointer over the tab shows nothing. This is the setting
    `docking.show-auto-hidden-windows-on-hover` (options page, "Show auto-hidden windows on mouse over"), **off by
    default** (operator, 2026-12-18), which agents may change.
  - On, moving the pointer onto the tab does the same as a click (public documentation), the focus included (decision).
- **DOCK-061** — **What slides a window back, and what does not** (observed 2026-12-23, answer 26; before, every press of
  the mouse outside the window slid it back).
  - It slides back on a press in the area that holds the documents and the docked tool windows, such as on the text of a
    document or on the title bar of a docked tool window, which has the focus then; on Esc, which goes to the active
    document (DOCK-059); and on a click on its own tab (DOCK-033).
  - It stays in view, with the focus, while a menu of the menu bar is open and after Esc has closed that; on a click on an
    empty part of the toolbar row; on a click on the bare part of a strip, beside the tabs; while the pointer rests on
    another tab of the strip (DOCK-033 has the setting that changes this); and while the main window is resized
    (DOCK-060).
  - After a click on its own tab the focus is in the main window and not in the document, so that the next keys change no
    text. Shortcuts work.
  - A window that came into view without the focus (BUILD-050) follows the same rules.
- **DOCK-062** — **Closing a window slid into view and getting it back** (observed 2026-12-23, answer 30). Its close button
  closes that window only, whatever OPTENV-022 says, and its tab leaves the strip; the other windows of its hidden group
  keep their tabs, and none of them comes into view. Its command in the View menu brings it back hidden at the same edge,
  with its tab at the same place among the others, and slid into view at the size it had (DOCK-060), with the focus.
- **DOCK-034** — While an auto-hidden window is slid into view, its pin docks it again, so that it stays visible
  (public documentation: the slid-out window can be pinned to stay fully visible). Until then its title bar shows the
  pin lying on its side (DOCK-002), and afterwards the upright one.
- **DOCK-048** — **A window slid into view is alone in its pane**: it has its title bar and its content, and no tabs at
  the bottom, also when it was hidden together with the others of its tab group. Their names are on the edge of the main
  window already (DOCK-041), right beside it, and the user changes between them there (operator, 2026-12-19). When the
  group is docked again, its tabs are back, with the window that was in view selected.
- **DOCK-060** — **Resizing a window slid into view** (operator, 2026-12-23: the resize pointer showed at the edge of a
  docked window at the bottom, and not at that of one that is not pinned). A window slid into view is resized by the
  splitter beside its inner edge, the one toward the documents; its other edges stay. *Revised (2026-12-24, observed,
  answers 21 to 25 and 27; before, the splitter was not drawn and as wide as the one beside a docked pane, the edge
  followed the pointer, and the size was a share of the area that belonged to the hidden group and was not kept):*
  - **Where the window stands.** Its outer border line lies directly beside the part of the strip that holds the names of
    the hidden windows, 6 px (the main window's margin) outside the border of the documents. Along that edge it is as long
    as the area that holds the panes, so it does not reach over the strip or the margin of a neighboring edge.
  - **The splitter** is a strip in the frame background over the whole inner edge, outside the window's border line, and
    nothing shows through it. It is 3 px wide at the bottom, the right and the top, and 6 px at the left. The pointer that
    says which way it moves shows over the strip, and at the bottom and the right over the border line beside it, too.
    Resting the pointer on it changes nothing. While the button is held on it, it is darker (THEMEDARK-540). A press on
    it is not a click outside the window: the window stays in view and keeps the focus. A press without a move changes
    nothing.
  - **Dragging** leaves the window as large as it is. A line as wide and as long as the splitter follows the pointer, a
    shade over what lies below it (THEMEDARK-541), and stops at the least and the greatest size. The window takes the new
    size when the button is released.
  - **The size is a number of pixels**, from border line to border line. Each window has its own, a width for the left
    and right edge and a height for the top and bottom edge. Resizing one window changes no other window of its hidden
    group, and the size of the docked group and the sizes of its windows slid into view do not change each other. A
    window that was never resized slides into view with 23% of the area that holds the panes (decision; the sizes that
    the product gives at first follow no rule that was seen).
  - **The least size** is 27 px at every edge, which is the title bar with no content to speak of. **The greatest size**
    leaves 14 px of what lies behind visible beyond the splitter.
  - **A smaller main window** shows the window only as large as the greatest size allows then. The window's own size does
    not change by that, and it is back as soon as there is room. It never gets smaller than the least size by that
    (decision).
  - **It is kept** with the layout (DOCK-049), also while the window is docked, floats or is closed. Reset Window Layout
    (DOCK-036) forgets it.
  - Esc during the drag ends it, and the window stays as large as it is (DOCK-059).
  - The command is `window.resize-slid-out-window` with the `size` in pixels. A size below the least one gives the least
    one; a size above the greatest one is kept, and the window shows as large as there is room. Without a window slid into
    view the command refuses and says so. Agents can run it too, as it changes nothing but a size on the screen. The
    state `shell.docking` gives the window's own size as `slidOutSize`, which is empty while no window is slid into view or
    the one that is has not been resized at such an edge.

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
  main window, places and sizes of floating ones in logical pixels. The sizes that windows slid into view were given are
  kept, too, for each window (DOCK-060; *revised 2026-12-24, observed, answer 22; before, they were not kept*). Which
  window is active and which one is slid into view is not kept. The layout belongs to the user, not to a solution. A change is written half a second after the last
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
  nearest monitor (decision, 2026-12-20). Where the desktop does not let a program choose places, as on Wayland, only the
  size of the main window is kept; floating tool windows are inside it there and keep their places, too (DOCK-070; *revised,
  reported by the operator 2026-12-24*). Of a panel that the user made a window, the size of the window is kept as well (DOCK-071).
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
- **DOCK-064** — **Several arrangements** (decision, 2026-12-24). A feature can switch to an arrangement of tool windows of
  its own, known by a name, and back again, as a debugging session does (DEBUGRUN-003). One arrangement is in force at a
  time; without such a feature it is the usual one.
  - An arrangement is where the tool windows are: which are open, docked, floating, tabs of one group or hidden at an
    edge, their sizes, the selected tab of each group, and the shares of the splitters. Documents, their tabs and groups,
    and the toolbars are no part of it and stay as they are.
  - The first time, an arrangement begins as a copy of the one in force, with the windows open that the feature names.
    What the user changes while it is in force changes no other one, and it is there again the next time.
  - A window that the feature names and that a kept arrangement has never known, because it came with a newer version of
    Rustide, opens at its place, too, behind the tab in view there, instead of what DOCK-050 says. One that the user closed
    in it is known and stays closed (decision, 2026-12-25).
  - Reset Window Layout (DOCK-036) puts back only the arrangement in force. One of a feature then has the default layout
    with the windows open that the feature names.
  - The focus, and the text field in use, stay in a tool window that is open in both arrangements. It comes into view if
    another tab was selected there or it is hidden at an edge, since nobody can work in what is not seen. If it is not
    open in the other one, the focus goes to the active document (DOCK-044). A user who works in a document stays there.
  - A floating window that both arrangements have at the same place stays as it is, without closing and opening again.
  - A drag of a tool window or a splitter ends without a change, and an open window position menu closes, because what they
    act on may be gone. Other lists and menus stay open.
  - Every arrangement is kept with the window layout (DOCK-049 to DOCK-054, ADR 0008). Rustide always starts with the usual
    one, also when it was closed while another one was in force.
  - The state `shell.docking` names the arrangement in force as `arrangement`, which is empty for the usual one.
- **DOCK-037** — **The Window menu** (observed 2026-12-23, answer 15) has these groups of rows, from top to bottom, with
  a separator between them. What it holds depends on where the user works when it opens:
  1. "New Window"; "Split" and "Split Side by Side", or "Remove Split" while the editor is split (SPLIT-004, SPLIT-018,
     SPLIT-034). The user works in a tool
     window, or no document is open: none of them can be chosen;
  2. the rows that move the window:
     - in a tool window: "Float", "Dock", "Dock as Tabbed Document", "Auto Hide" and "Close" with "Shift+Esc". They act on
       that window and can be chosen as in its window position menu (DOCK-021). Where that menu has the row of DOCK-071,
       this one has it at the same place;
     - in a document: "Float", "Dock" and "Auto Hide". "Float" can be chosen, too,
       and "Dock" while the document floats (DOCWELL-070); "Auto Hide" never. *Revised (2026-12-30; before, documents could not float,
       and "Float" was not implemented);*
     - in neither: "Float", "Dock", "Auto Hide" and "Close", none of which can be chosen;
  3. "Pin Tab", which can be chosen in a document only (DOCWELL-011), and there also the submenu "Set Tab Color";
  4. "Save Window Layout", the submenu "Apply Window Layout", "Manage Window Layouts" and "Reset Window Layout" (DOCK-036);
  5. "Show Sidebar Tabs" with a check mark, "Auto Hide All", "Close All Tabs", "Close Document Tabs" and "Restore Closed
     Tab" with "Ctrl+K, Ctrl+Z";
  6. one row for each open document with its number before its name, "1 Vessel.cs", the active one with a check mark, and
     "Windows...". A document's row activates it. The rows are in the order of the tabs, there are at most as many as the
     setting of OPTENV-026 says, and a name has its "*" as in the other lists of documents (decision).

  Not implemented yet, and so drawn red (AGENTS.md rule 30): "New Window", "Dock as Tabbed
  Document" (DOCK-024), "Set Tab Color", the saved layouts, "Show Sidebar Tabs", "Auto Hide All" and "Windows...". Whether
  they can be chosen comes with their behavior. "Close All Tabs" and "Close Document Tabs" are disabled while there is no
  tab for them, and "Restore Closed Tab" while no tab was closed (observed, answer 15; DOCWELL-059, DOCWELL-060). "Close" and "Pin Tab" have an icon; "New Window", "Split", "Close All Tabs" and "Close
  Document Tabs" have one, too, of which only that of "Split" is drawn yet; no other row has one. The state `shell.menus` lists the rows as they are at the moment, so an agent reads what
  a person sees. *Revised (2026-12-24, observed, answer 15; before, from public documentation of an older version, the menu
  had the rows "Hide" and "Close All Documents", and none for layouts, sidebar tabs, closed tabs and documents).*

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
  window, so that every shortcut works at once. When nothing had the focus before, nothing takes it. *Revised
  (2026-12-24, observed, answer 26; before, this held for every way to slide back):* after a click on the tab of the window
  slid into view the focus goes to the main window, also when a document is open (DOCK-061).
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
| Pane beside a splitter, least size | 30 px from border line to border line (answer 9) | pixel row |
| Splitter beside a window slid into view, Dark | 3 px of frame background at the bottom, right and top edge, 6 px at the left (answers 21, 27 and 28) | pixel rows and columns |
| Zone of its resize pointer | the splitter, and at the bottom and right edge the window's border line of 1 px beside it (answer 28) | scanned one pixel at a time |
| Window slid into view, least size | 27 px from border line to border line (answers 24 and 27) | pixel rows and columns |
| Window slid into view, greatest size | the splitter and 14 px of what lies behind stay visible (answers 24, 25 and 27) | pixel rows and columns, three sizes of the main window |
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
   **Observed 2026-12-23** (100% display scale, dark theme):
   - **A window slid into view** (hidden, not pinned): the same five rows as DOCK-021, with other rows disabled:
     "Float"; "Dock"; "Dock as Tabbed Document"; "Auto Hide", disabled; "Close" with its cross and "Shift+Esc". Opened
     by a click on the button of a Solution Explorer slid out from the right strip, the menu was 284 px wide and
     116 px high (x 1631 to 1914, y 90 to 205: five rows of 22 px, and 3 px of border and fill above and below); its
     upper border is the row of pixels below the title bar's button row, and as it had no room to the right of the
     button it lay with its right side at the right edge of the screen, over the strip of tabs. The button shows the
     light square while the menu is open (DOCK-020). Capture 2026-12-23-18-48-02.png.
   - **A floating window:** "Float", disabled; "Dock"; "Dock as Tabbed Document"; "Auto Hide", disabled; "Close" with
     its cross and "Shift+Esc". Opened by Alt+-, with the access keys underlined (F, K, T, A, C). Capture
     2026-12-23-19-03-57.png (the window's title bar lay above the screen then, see answer 29, so the menu stands at
     the upper left corner of what was visible of the window; where it stands below the button was not captured).
   - **A tool window docked as a tabbed document:** four rows and no icon: "Float"; "Float All"; "Dock"; "Auto Hide",
     disabled. There is no "Dock as Tabbed Document" and no "Close" in it. Opened by Alt+-, it hangs below the left
     end of the window's tab. Capture 2026-12-23-19-05-10.png. The tab itself looks like the tab of a document
     without a tab color (DOCWELL-040), and it was placed before the tab of the one document that was open
     (2026-12-23-19-04-29.png).
   - **What the rows did.** "Dock as Tabbed Document", chosen for the floating Output window, made it a tab among the
     documents. "Dock", chosen there, put it back into the docked group it had been dragged out of, at its former
     place among that group's tabs (fifth of six) and in view (2026-12-23-19-05-57.png). After each of the two the
     status bar named the window as docked.
3. Partly answered: tool windows drag by the title bar (DOCK-026). Still open: how far must the pointer move before a
   drag starts? Dragging the title bar of a docked group drags only the window in view (DOCK-057).
   **Observed 2026-12-23** (title bar of the docked Solution Explorer, in a pane with two more tabs; the left button
   held, the pointer moved to the left one pixel at a time with a third of a second at each): nothing changed during
   the first 4 px; with the fifth pixel the drag had begun: the pane left its place, the window floated under the
   pointer, and the dock targets showed. A press without a move, and a move of up to 4 px, drag nothing. Only the
   horizontal direction was tried.
   *Differs from DOCK-057:* the drag by the title bar took the **whole group** out, not only the window in view. The
   pane at the right was gone at once and the documents took its room (2026-12-23-18-49-23.png), and dropped on the
   left edge target the pane there held all three windows with their tabs in the same order and the same one in view
   (2026-12-23-18-51-48.png). Dragging one window out by its tab is in answer 29.
4. How does a dock target look while the pointer is over it? (In the capture the hovered target was under the drop
   preview.)
   **Observed 2026-12-23:** a target under the pointer always lies inside its own drop preview, so it is seen through
   the preview's tint, like everything else there; where the cross lies partly outside the preview, the two looks can
   be compared in one picture. Under the same tint the glyph of the hovered target is brighter than that of the
   target beside it (#ADA6DD against #8D86BD; the tint taken off, that is about #D6D6D6 against the #A0A0A0 of a
   target at rest), and its border is a little lighter (#524B82 against #4D467D; about #3E3E3E against #353535). Its
   fill is that of the others. The cross and the edge targets are drawn above the preview and above the dragged
   window. Capture 2026-12-23-18-50-31.png (the inner left target of the cross over the documents is hovered) and
   2026-12-23-18-49-56.png (the right edge target).
5. Answered by the operator: it floats where it was dropped (DOCK-043).
6. Partly answered: Ctrl + double-click toggles floating and docked (DOCK-029). Still open: what does a plain
   double-click on a docked or floating title bar do?
   **Observed 2026-12-23:**
   - **Floating title bar, plain double-click:** the floating window is maximized. It fills the work area of its
     display (1920 × 1040 px on the primary one, above the task bar), covering the main window, and its middle
     title bar button changes from the square with the thick upper edge to two overlapping squares. A second
     double-click on the title bar gives it its former place and size back. Capture 2026-12-23-19-07-31.png
     (maximized) and 2026-12-23-19-07-55.png (back).
   - **Floating title bar, Ctrl + double-click:** the window went back into the docked group it came from, at its
     former place among the tabs (DOCK-029). Once seen: the window in view in that group afterwards was the one that
     had been in view before (Call Hierarchy), not the one that came back (Output), where the "Dock" row of the
     menu had put Output in view (answer 2). Capture 2026-12-23-19-08-54.png.
   - **Docked title bar, plain double-click:** not tried.
7. When dropped on an edge or outer target, how big is the new pane (fixed size, half, or the window's previous size)?
   **Observed 2026-12-23** (the dragged group had been docked at the right, 448 px wide over the full height; while
   dragged it floated 448 × 914 px; main window 1920 × 1040 px; the document area then reached from x 6 to x 1913 and
   from y 71 to y 984):
   - **Edge targets of the main window: the width the dragged window has.** Over the right edge target the preview
     reached from x 1472 to x 1919 (448 px) and from y 65 to y 990, the whole height between the toolbars and the
     bottom strip (2026-12-23-18-49-56.png). Over the left edge target it reached from x 0 to x 447 (448 px;
     2026-12-23-18-51-42.png). Dropped there, the pane's border lines stood at x 6 and x 435, so the pane is 430 px
     wide, with the 6 px margin of the main window before it and the 6 px splitter after it, and the documents begin
     at x 442 (2026-12-23-18-51-48.png). The pane has the whole height, y 71 to y 984 with its tabs below. So the
     preview shows the dragged window's width counted from the window's edge, and the pane that results is 18 px
     narrower than the window was.
   - **At most half.** A group that was docked along the top over the whole width (1908 px) and was then dragged
     onto the right edge target became a pane from x 960 to x 1913, half of the main window's 1920 px
     (2026-12-23-18-59-53.png). Along the top the same: answer 28. So an edge target gives the dragged window's
     width or height, but not more than half of the area between the edges.
   - **Outer targets of the cross over the documents: the same width, beside the documents.** Over the outer left
     target the preview reached from x 6 to x 453 (448 px) and from y 71 to y 984, the height of the document area
     only (2026-12-23-18-50-34.png). Not dropped there.
   - **Inner targets of the cross over the documents: half of the document area.** Inner left: x 6 to x 959 (954 of
     1908 px), full height of the area; inner top: y 71 to y 527 (457 of 914 px), full width
     (2026-12-23-18-50-31.png and 2026-12-23-18-50-32.png). Not dropped there.
   - The preview's border is 5 px of #3F3F3F to #404040 inside these rectangles, and its fill over the editor's
     #1E1E1E measures #3F386F, as recorded.
8. Partly answered: clicking the tab brings the window into view, hovering only if the user wants it, and losing focus
   hides it again (DOCK-032, DOCK-033). Still open: how long after the pointer rests on the tab does it slide out, how
   long after focus leaves does it hide, and is there an animation? Please record a short video.
   **Observed 2026-12-23**, only what single pictures can show: with the operator's settings, resting the pointer on
   a tab for a second slid nothing out; the tab only took its look under the pointer (answer 17). A window was fully
   in view in a picture taken 1.2 s after the click on its tab, and fully gone in one taken 1 s after the click that
   sent it back. Whether it moves in between, and how long that takes, stays open: no video was taken.
9. Partly answered: 6 px gap of frame background (DOCK-019). Still open: the pointer shape over a splitter, whether it
   highlights, and the minimum pane size.
   **Observed 2026-12-23** (the gap between the documents and a pane docked at the right, x 954 to 959; main window
   1920 × 1040 px, 100% display scale):
   - **Pointer.** The left-and-right resize shape over x 955 to 959, which is 5 of the gap's 6 px; the arrow on the
     first pixel of the gap and on the border lines at both sides. (Round 1 saw the same for the gap above a pane
     docked at the bottom: the up-and-down shape over 5 of its 6 rows, answer 21.)
   - **Highlight.** None while the pointer rests on it. While the button is held on it the gap turns black-grey
     (#0F0F0F where it is #1F1F1F), over its 6 px and the whole length of the splitter. During the drag the panes
     keep their sizes and a line of the same 6 px and the same #0F0F0F follows the pointer; on release the panes take
     the new sizes. Captures 2026-12-23-19-00-29.png (pressed) and 2026-12-23-19-00-38.png (during the drag).
   - **Least size.** Dragged to the right edge of the main window, the line stopped at x 1878 to 1883, and the pane
     was 30 px wide afterwards (border lines at x 1884 and x 1913). Its content is cut off at that width; no title
     and no tab label fit, only the first title bar button. Capture 2026-12-23-19-00-39.png. How small the document
     area can get was not tried.
10. Tab overflow: what happens when a tab group has more tabs than fit?
    **Observed 2026-12-23** (the group of Solution Explorer, Git Changes and Notifications, made 154 px wide by its
    splitter): all tabs stay, and all get narrower together. The three shared the pane's width in equal parts of about
    51 px, and each label was cut at its end with three dots ("Soluti...", "Git C...", "Notifi..."). There is no
    button for the tabs that do not fit, no scrolling and no second row. At 30 px (answer 9) no label shows at all.
    Capture 2026-12-23-19-01-06.png. With more than three tabs it was not tried.
11. Answered by the public documentation: the layout is kept across restarts (DOCK-035).
12. Partly answered: what Reset Window Layout does (DOCK-036). Still open: does it ask for confirmation? Please
    capture any prompt.
    Not answered 2026-12-23: the Observer must not reset the operator's layout, so the row was not chosen.
13. Is there a focus border or other mark when a tool window has keyboard focus, beyond the accent line?
    **Observed 2026-12-23:** no. The pane's border lines are the same #3D3D3D with and without the focus, and nothing
    is drawn around the pane or its content. What changes in the title bar is what DOCK-003 and DOCK-018 have: the
    2 px accent line under the upper border line, the grip dots, and the title in near-white. Captures
    2026-12-23-19-08-54.png (the docked group at the bottom has the focus) and 2026-12-23-19-05-57.png (it has not).
    Marks inside a window's content (a selected row, a caret) were not looked at.
14. When a closed tool window is shown again from the View menu, does it come back where it was before it was closed
    (docked, floating or auto-hidden, same size)? Please close Solution Explorer while it is floating, reopen it from
    the View menu, and capture the result; then the same while it is auto-hidden.
    **Observed 2026-12-23**, for a floating window: yes. Output, floating alone at a place of its own, 1458 × 403 px,
    was closed by the cross of its title bar and shown again by View > Output: it came back floating, at the same
    place and with the same size, with the focus. Captures 2026-12-23-19-08-05.png (closed) and
    2026-12-23-19-08-34.png (shown again). The Solution Explorer was not used for it, since closing it would have
    brought another window of its group into view. For a hidden window: see answer 30.
15. Please capture the current Window menu open: the published screenshot behind DOCK-037 is of an older version.
    It lists both "Hide" (Window menu) and "Close" (window position menu, DOCK-021); is that still so?
    **Observed 2026-12-23:** no "Hide" any more; the Window menu has "Close" with "Shift+Esc" in its place. The menu
    has other rows depending on what has the focus (rows in their order, `|` for a separator line):
    - **A docked tool window has the focus:** "New Window" and "Split", both disabled | "Float"; "Dock", disabled;
      "Dock as Tabbed Document"; "Auto Hide"; "Close" with a cross icon and "Shift+Esc" | "Pin Tab", disabled |
      "Save Window Layout"; "Apply Window Layout" with a submenu; "Manage Window Layouts"; "Reset Window Layout" |
      "Show Sidebar Tabs", checked; "Auto Hide All"; "Close All Tabs"; "Close Document Tabs"; "Restore Closed Tab"
      with "Ctrl+K, Ctrl+Z", disabled | one numbered row for each open document, the active one checked
      ("1 Vessel.cs"); "Windows...". Capture 2026-12-23-19-09-17.png.
    - **A document has the focus:** "New Window"; "Split" | "Float"; "Dock", disabled; "Auto Hide", disabled |
      "Pin Tab"; "Set Tab Color" with a submenu | the four layout rows | the same five rows from "Show Sidebar Tabs"
      to "Restore Closed Tab" | the numbered documents; "Windows...". There is neither "Dock as Tabbed Document" nor
      "Close" in it. Capture 2026-12-23-19-09-22.png.
    - **No document open and no tool window with the focus** (right after the start): "New Window" and "Split",
      disabled | "Float", "Dock", "Auto Hide" and "Close" with "Shift+Esc", all four disabled | "Pin Tab", disabled |
      the four layout rows | "Show Sidebar Tabs", checked; "Auto Hide All"; "Close All Tabs", "Close Document Tabs" and
      "Restore Closed Tab", all three disabled | "Windows...". Capture 2026-12-23-18-34-30.png.
    Icons stand before "New Window", "Split", "Close", "Pin Tab", "Close All Tabs" and "Close Document Tabs" only.
    *Differs from DOCK-037* in the rows named there: no "Hide"; "Close All Documents" is not there, "Close All Tabs"
    and "Close Document Tabs" are; and the rows for saved layouts, "Show Sidebar Tabs", "Restore Closed Tab", the
    numbered documents and "Windows..." are not in DOCK-037.
16. Partly answered: in the auto-hide capture, the whole right-hand group (Solution Explorer, Git Changes,
    Notifications) shows as tabs on the right edge (DOCK-041), which again points to the whole group being hidden.
    Still open: was that one Auto Hide or pin click on the group, with the default settings, or three separate ones?
    Please auto-hide one window of a group with default settings and capture the result.
    **Observed 2026-12-23** (the operator's settings; the option that governs it was not looked at, so this is not
    known to be the default): one click on the pin of the docked Solution Explorer, which shared its pane with Git
    Changes and Notifications, hid all three; the right strip then showed "Solution Explorer", "Git Changes",
    "Notifications" from top to bottom, the order of the group's tabs (2026-12-23-18-44-14.png). One click on the pin
    of the Solution Explorer slid into view docked all three again, at the place and width the group had before
    (2026-12-23-18-48-21.png). The same was seen for the group of six at the bottom (answer 21).
17. How does an auto-hidden tab look when the pointer is over it, and while its window is slid into view (the bar
    color, the label color, any fill)? Please capture both, at 100% display scaling.
    **Observed 2026-12-23** (bottom strip of six hidden windows, 100% display scale, dark theme):
    - **Under the pointer** the tab's bar takes the accent color (#7160E8 where it is #383838 at rest; same place and
      size, 6 px high and as long as the label) and its label turns near-white (#FAFAFA where it is #B2B2B2 at rest).
      There is no fill and no border, and the pointer stays an arrow. Capture 2026-12-23-18-39-08.png (the pointer
      rests on "Task List").
    - **While its window is slid into view** the tab has no mark of its own: with the pointer elsewhere its bar is
      #383838 and its label #B2B2B2, like every other tab of the strip (capture 2026-12-23-18-38-54.png: Output is in
      view and has the focus, the pointer is over the editor). Right after the click that slid the window out, the tab
      shows the look above only because the pointer still rests on it (capture 2026-12-23-18-36-37.png).
18. On the left edge, which way does the label turn: does it also read top to bottom, or bottom to top? Is there a
    top auto-hide strip, and how does it look? Please auto-hide a window docked on the left and capture the edge.
    **Observed 2026-12-23** (the group of the Solution Explorer docked at the left edge and hidden there by its pin):
    - **Left edge.** The label reads top to bottom there as well: it is turned the same way as on the right edge, a
      quarter turn clockwise, so on the left the tops of the letters face the document well and the baseline faces
      the window's outer edge. The strip is the mirror of the right one in its measures: 31 px wide (x 0 to 30, the
      document well's border line at x 31), the bar at the outer side (x 0 to 5, #383838), 6 px of strip, the label
      line 12 px across (x 12 to 23), then 7 px of strip to the inner edge. The tabs begin at the top of the strip
      (y 71) and are as long and as far apart as on the right: 90 px, 12 px bare, 64 px, 12 px bare, 68 px for
      "Solution Explorer", "Git Changes", "Notifications". Capture 2026-12-23-18-52-19.png.
    - **Top edge:** see answer 28.
19. Is the order of tabs on an edge the order in which windows were hidden (DOCK-041 infers that), or a fixed order?
    When a window is pinned back and later hidden again, where does its tab go?
    **Observed 2026-12-23:** the order on an edge is the order of the tabs of the hidden group, not the order of
    hiding. A group hidden as a whole shows its tabs in the order of its tab strip, and pinned back and hidden again
    it shows them in that order again (seen at the right edge, at the bottom edge and, after the group was docked
    there, at the left and top edges: 2026-12-23-18-44-14.png, 2026-12-23-18-52-19.png, 2026-12-23-18-57-23.png).
    A single window that was closed while hidden and shown again came back at its former place among the tabs
    (second of six), not at the end (answer 30). Not seen: two separate groups hidden at the same edge, so whether a
    group hidden later comes after the tabs already there (DOCK-041) stays inferred.
20. When an edge has no auto-hidden windows, does its strip disappear and give its 31 px to the dock area? When the
    tabs are longer than the edge, what happens (clipping, scrolling, an overflow button)?
    **Observed 2026-12-23**, the first half: yes. With the group at the right hidden, the right strip is 31 px wide
    (x 1889 to 1919) and the document well's border line stands at x 1888 (2026-12-23-18-44-14.png). With the group
    docked again and nothing hidden at the right, there is no strip: the pane's border line stands at x 1913 and only
    the 6 px margin of the main window follows (2026-12-23-18-48-21.png). So 25 px go back to the panes, and the
    remaining 6 px are the margin that is there on every side. The same on the left edge: no strip before a group was
    hidden there (the pane's border line at x 6), 31 px with it (2026-12-23-18-51-48.png and 2026-12-23-18-52-19.png).
    The second half (more tabs than the edge is long) was not tried.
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
23. Does resizing the docked tab group change the height that its windows slide out to once the group is hidden
    again? (Left open in answer 22.)
    **Observed 2026-12-23** (same window and layout as in answer 21, six windows hidden as one group on the bottom
    strip): no. Output slid into view 224 px high and the Error List 297 px. Pinned, the group was docked 287 px high
    (border lines at y 703 and y 989); the splitter above it was dragged 100 px upward, which made the docked group
    387 px high (y 603 to 989). Hidden again by the pin, Output slid into view 224 px high and the Error List 297 px
    high, as before. Captures 2026-12-23-18-37-08.png (docked, resized), 2026-12-23-18-37-55.png and
    2026-12-23-18-38-07.png (slid into view afterwards). So the docked height and the heights of the windows slid
    into view are kept apart in both directions (answer 22 has the other one).
24. What are the least and the greatest height of a window slid into view from the bottom strip?
    **Observed 2026-12-23** (main window maximized, 1920 × 1040 px; the area that holds the panes reaches from y 71,
    the upper edge of the row of document tabs, to y 990, which is 920 px):
    - **Least: its title bar alone.** The upper edge of Output was dragged down to the strip of tabs (the pointer went
      to y 986). The line that follows the pointer during the drag (answer 21) stopped at y 961 to 963 and went no
      further; released, the window was 27 px high (border lines at y 964 and y 990): the upper border line, the 2 px
      accent line, the title bar with its title and its three buttons, and the lower border line. None of its content
      is left. It stays in view and keeps the focus, and it can be dragged larger again from the same edge. Captures
      2026-12-23-18-38-21.png (during the drag) and 2026-12-23-18-38-27.png.
    - **Greatest: the area less 17 px.** The upper edge was dragged up into the toolbar (the pointer went to y 70,
      above the area). The line stopped at y 85 to 87; released, the window was 903 px high (y 88 to 990), with its
      3 px strip above it at y 85 to 87. Of the documents and of the Solution Explorer docked at the right only the
      uppermost 14 px stay visible (y 71 to 84: the upper part of the row of document tabs and of the Solution
      Explorer's title bar). Captures 2026-12-23-18-39-40.png (during the drag) and 2026-12-23-18-39-41.png.
    *Differs from DOCK-060*, which has at least 5% and at most 95% of the area: 27 px is 2.9% of the 920 px, and
    903 px is 98.2%. What was seen fits fixed limits in pixels (the title bar; 14 px of what lies behind plus the
    strip) rather than shares, but only this one size of the main window was measured.
25. What happens to a window slid into view from the bottom strip when the main window gets lower than it?
    **Observed 2026-12-23:** it stays in view, keeps the focus, and is shown only as high as the greatest height of
    answer 24 allows in the smaller window; its own height is not changed by that and is back as soon as there is
    room again.
    - Output was 903 px high in the maximized window. With the main window made 695 px high (not maximized; the area
      that holds the panes then reaches from y 72 to y 644 of the window, 573 px), Output showed 556 px high (y 89 to
      644), which is the area less 17 px, as in answer 24. Maximized again it was 903 px high again. Captures
      2026-12-23-18-40-42.png and 2026-12-23-18-41-00.png.
    - Given 489 px (y 502 to 990) and the main window made 455 px high (area 333 px, y 72 to 404), Output showed 316 px
      high (y 89 to 404), again the area less 17 px; maximized again it was 489 px high. Captures
      2026-12-23-18-41-14.png, 2026-12-23-18-41-18.png and 2026-12-23-18-41-25.png.
    Not tried: a main window so low that not even the title bar of the window slid into view has room.
26. Does a window slid into view slide back when the focus goes to another tool window, to a document, to a menu?
    What else sends it back, and what leaves it in view?
    **Observed 2026-12-23** (Output slid into view from the bottom strip, 489 px high, with the focus; one document
    open; the Solution Explorer docked at the right):
    - **It slides back** on a click into the text of the document (2026-12-23-18-42-50.png); on a click on the title
      bar of the docked Solution Explorer, which then has the accent line of the active tool window
      (2026-12-23-18-42-00.png); on Esc, after which the document has the focus (2026-12-23-18-42-30.png); and on a
      click on its own tab on the strip (2026-12-23-18-43-05.png), a third click bringing it out again
      (2026-12-23-18-43-07.png).
    - **It stays in view**, with the accent line of the active tool window on its title bar, while a menu of the
      menu bar is open (Edit, opened by a click) and after that menu is closed with Esc (first Esc: the menu closes
      and its title stays highlighted; second Esc: the menu bar is left); on a click on an empty part of the toolbar
      row; on a click on the bare part of the strip of tabs, beside the tabs; while the pointer rests on another tab
      of the strip; and while the main window is resized (answer 25). Captures 2026-12-23-18-41-43.png (menu open),
      2026-12-23-18-41-46.png (menu closed), 2026-12-23-18-42-48.png (toolbar), 2026-12-23-18-43-03.png (strip).
    - **The focus after a second click on its tab.** The window slid back, but the document did not get the focus:
      its tab showed neither the pin nor the close button, which it shows while the document has the focus, and the
      Down key afterwards moved neither the caret of the document (the line number in the row below the text stayed)
      nor the selection in the Solution Explorer; nothing on the screen changed (2026-12-23-18-43-31.png and
      2026-12-23-18-43-32.png are equal pixel for pixel). *Differs from DOCK-044*, which sends the focus to the active
      document when a window slides back. After Esc the document does have it.
    Not tried: the focus going to a floating tool window, to a dialog, or to another program.
27. How does a window slid into view from the right or the left edge differ from one at the bottom: where is its
    splitter, how wide is it, and what does it cover?
    **Observed 2026-12-23** (main window maximized, 1920 × 1040 px, 100% display scale; the group of the Solution
    Explorer hidden at the right edge by its pin, the group of six at the bottom still hidden; the document well's
    border lines then stand at x 6 and x 1888, y 984 at the bottom, and its tab row begins at y 71):
    - **Right edge: where it stands.** The Solution Explorer slid into view with border lines at x 1507 and x 1894 and
      at y 71 and y 984: 388 px wide and as high as the document well. Its outer border line stands 6 px outside the
      well's (x 1894 against x 1888), directly beside the 25 px of the strip that hold the labels (x 1895 to 1919); in
      the same way the lower border line of a window at the bottom stands at y 990, 6 px below the well's, directly
      above the 25 px of the bottom strip. Neither takes the margin toward the other strip: the window at the right
      ends at y 984 and does not reach down to y 990, and with the right strip there the window at the bottom reaches
      from x 6 to x 1888 only. Its width is its own: docked, the same group was 448 px wide (x 1466 to 1913). Its pin
      lies on its side, and it shows no tabs of its group. Capture 2026-12-23-18-44-45.png (right) and
      2026-12-23-18-47-13.png (bottom, with the right strip).
    - **Right edge: the splitter** is at the inner side, left of the window: a strip 3 px wide in the frame background
      (#1F1F1F, x 1504 to 1506) over the whole height of the window, then the window's border line (x 1507). The
      pointer has the left-and-right resize shape over x 1504 to 1507 (4 px: the strip and the border line), the shape
      of what lies there one pixel further left, and the arrow from x 1508 on; so in the title bar's height as in the
      middle of the window. Dragging shows the same half-transparent dark line, 3 px wide, that follows the pointer,
      and the window takes the new width on release (as answer 21 has it for the bottom).
    - **Right edge: least and greatest width.** Dragged toward the strip the line stopped at x 1865 to 1867, and the
      window was 27 px wide afterwards (border lines at x 1868 and x 1894), the same 27 px as the least height at the
      bottom (answer 24); its content is simply cut off at that width (2026-12-23-18-45-41.png, during the drag, and
      2026-12-23-18-45-42.png). Dragged to the left edge of the main window the line stopped at x 20 to 22, and the
      window was 1872 px wide (x 23 to 1894): the width between the well's left border line and the strip of labels
      (x 6 to 1894, 1889 px) less 17 px, of which 14 px of the document well stay visible and 3 px are the strip; the
      same rule as for the greatest height (2026-12-23-18-46-28.png and 2026-12-23-18-46-33.png).
    - **Left edge.** The same group, docked at the left edge and hidden there, slid into view with border lines at
      x 25 and x 409 and at y 71 and y 984: 385 px wide (docked it was 430 px, x 6 to 435), its outer border line
      again directly beside the 25 px of the strip that hold the labels (x 0 to 24). Capture 2026-12-23-18-52-59.png.
    - **Left edge: the splitter is wider.** At the inner side, right of the window's border line (x 409), lies a strip
      **6 px** wide in the frame background (x 410 to 415) over the whole height, where the right and the bottom edge
      have 3 px. The pointer has the left-and-right resize shape over exactly these 6 px (x 410 to 415) and not over
      the border line: the arrow up to x 409, and the shape of what lies there from x 416 on. The line that follows
      the pointer during a drag is 6 px wide here and lighter (the editor's #1E1E1E shows as #171717 through it, where
      the 3 px line shows it as #0F0F0F).
    - **Left edge: greatest width.** Dragged to the right edge of the main window the line stopped at x 1894 to 1899,
      and the window was 1869 px wide (x 25 to 1893): the width from the strip of labels to the border line of the
      documents at the right (x 25 to 1913, 1889 px) less 20 px, of which 14 px of what lies behind stay visible and
      6 px are the strip. Captures 2026-12-23-18-53-54.png and 2026-12-23-18-53-55.png. The least width was not tried
      at the left.
    - **The widths are kept apart from the docked width** here too: after the window at the right had been 27 px,
      1872 px and again 388 px wide while slid into view, its pin docked the group 448 px wide, as before
      (2026-12-23-18-48-21.png).
    *Differs from DOCK-060* as answers 21 and 24 say, and in this: the splitter is not as wide at every edge (3 px at
    the bottom and the right, 6 px at the left), and the limits are the same count of pixels at every edge (27 px
    least; greatest so that 14 px stay visible beyond the splitter), not shares.
28. Is there a strip of tabs at the top edge, and how does a window slide into view from it? (The second half of
    question 18.)
    **Observed 2026-12-23** (the group of the Solution Explorer dragged by its title bar onto the top edge target of
    the main window, then hidden by its pin):
    - **Docked along the top** the group took the whole width (x 6 to 1913) under the toolbars, from y 71 down to its
      tabs, whose upper line stood at y 503; the row of document tabs began at y 530. The preview before the drop
      reached from y 65 to y 527: 463 px, half of the 926 px between the toolbars and the bottom strip (y 65 to 990),
      although the dragged window was higher than that (914 px). So along the top the new pane did not get the
      dragged window's height, where at the left and right it got its width; half is the upper limit, as answer 7
      has it for the right edge too. Captures 2026-12-23-18-56-38.png (preview) and 2026-12-23-18-56-44.png.
    - **The top strip** is the mirror of the bottom one: the tabs stand in one row from the left (x 6), each as long
      as its label, 12 px apart, with horizontal labels. The bar is at the outer side, toward the toolbars: y 65 to 70
      (6 px, #383838), then 6 px of strip, the label line 12 px across (y 77 to 88, capitals from y 77, baseline at
      y 85), then 7 px of strip; the row of document tabs begins at y 96, 25 px lower than without the strip (y 71).
      Capture 2026-12-23-18-57-23.png.
    - **Slid into view from the top** the Solution Explorer had its border lines at y 90 and y 386 (297 px high) and
      at x 6 and x 1913; its upper border line stands directly below the 25 px of the strip that hold the labels, as
      at the other edges. The splitter is below it: a strip 3 px high in the frame background (y 387 to 389). The
      pointer has the up-and-down resize shape over exactly these 3 px; on the border line above (y 386) it is the
      arrow. Capture 2026-12-23-18-57-56.png.
    - **The zone of the resize pointer at the four edges**, as scanned one pixel at a time: bottom, the 3 px strip and
      the border line beside it (4 px); right, the same (4 px); top, the 3 px strip alone; left, the 6 px strip alone.
29. What does dragging a tool window by its tab in a docked group do, as against dragging by the title bar
    (DOCK-057)?
    **Observed 2026-12-23** (the group of six docked at the bottom, 1454 × 387 px, Output in view; its tab was
    pressed and pulled straight up, one pixel at a time):
    - **Only that window comes out.** Output left the group and floated alone; the five others stayed docked, and the
      tab that had stood after it (Call Hierarchy) was in view. So the tab takes one window, and the title bar the
      whole group (answer 3). Capture 2026-12-23-19-06-58.png (during the drag) and 2026-12-23-19-07-00.png.
    - **How far.** Nothing came out during the first 30 px; with the thirty-first (the pointer then 21 px above the
      upper line of the row of tabs, which stands at y 989) the window floated and the dock targets showed. A first
      try that stopped after 12 px pulled nothing out (2026-12-23-19-02-33.png). What a move along the row of tabs
      does was not tried.
    - **Where it floats.** While it is dragged, the floating window shows one tab at its lower edge, with the label
      cut short ("Outp..."), and that tab is what stays under the pointer: the window hangs above the pointer, not
      below it. Dropped away from every target the window stays there, without the tab, with the title bar of a
      floating window (DOCK-010), 1458 × 403 px for a pane that had been 1454 × 387 px. Dropped with the pointer at
      y 300, the window therefore reached from above the upper edge of the screen down to y 310, and its title bar
      could not be reached with the pointer; it was brought back with Alt+- and the menu (answer 2). Capture
      2026-12-23-19-02-41.png.
30. What does the close button of a window slid into view close, and where does the window come back from the View
    menu? (The second half of question 14.)
    **Observed 2026-12-23** (the group of six hidden at the bottom; Task List, the second tab, slid into view 297 px
    high; the operator's settings):
    - **The cross closed that one window only.** Its tab left the strip, the other five tabs moved up, and no window
      was in view. Capture 2026-12-23-19-10-37.png.
    - **View > Task List brought it back hidden at the same edge**, with its tab again second of six, and slid into
      view at its former height of 297 px, with the focus. Capture 2026-12-23-19-11-07.png.
    So a closed window comes back in the state it was closed in: floating at its place and size (answer 14), or
    hidden at its edge and at its place among the tabs.
31. Does an undocked tool window stay in front of the main window, and does it go away with it (DOCK-031)?
    **Observed 2026-12-29**, with the window Threads dragged out by its tab: it stayed in front of the main window after
    a click into the editor below it (2026-12-29-13-22-16.png), went away when the main window was minimized, and was
    back at its place and size when the main window was. This confirms DOCK-031. Whether it has a button in the taskbar
    was not looked at, because the taskbar is outside the window that may be captured.
32. Partly answered by the operator's captures of 2026-12-30: the look of the preview over a row of tabs (DOCK-074). Still
    open: drag a floating tool window slowly along the row of tabs of a docked group. Which place does the tab get at
    which place of the pointer, do the other tabs move aside, and where does it go when the pointer is right of the last
    one? Then do the same over the title bar of a pane with a single window, and over the title bar of a pane with tabs
    (DOCK-075): is one of the two a target?
