# Scroll bars

Observed in: the measurements are those of the specs named below; nothing was observed for this spec
Observer: none; an implementing session wrote it from those specs and the operator's request
Sources: the operator, 2026-12-30 ("all scroll bars should have the top and bottom, left and right buttons"); EDITOR-036,
EDITOR-039, EDITOR-137, EDITOR-138, SETREE-014, SETREE-039, COMPLETION-106, DOCWELL-046, INHERIT-010

## Summary

Whatever scrolls in Rustide has a scroll bar with the same parts: an arrow at each end, a track between them, and a thumb.
The mouse does the same on each of them. This spec says what all have in common, and lists every place that scrolls. What
is special about one place is in the spec of that place.

## Requirements

Everything here is a **decision** of 2026-12-30 on the operator's request, unless marked otherwise.

### Looks

- **SCROLLBAR-001** — **Every scroll bar has its arrows** (operator): one at the top and one at the bottom of a vertical bar,
  one at the left and one at the right end of a horizontal one. They are the triangles of EDITOR-036, 5 px long, 9 px broad
  and 6 px from the end of the bar, in the color of THEMEDARK-017, and they look the same where nothing more can be scrolled
  to. Under the pointer the square of 17 px around the triangle is filled and the triangle is dark (THEMEDARK-812), and so
  it stays while the arrow is held, also when the pointer has left it. The thumb is lighter under the pointer
  (THEMEDARK-813; all three observed 2026-12-30) and while it is dragged (decision). A list that was measured with other
  sizes keeps them.
- **SCROLLBAR-002** — **The track** begins as far behind a triangle as that is from the end of the bar, so 17 px from the end.
  The thumb, the pages and all marks on the bar (search results, messages, bookmarks, changes) are between the arrows. The
  thumb is as long a part of the track as what is in view is of the whole, but long enough to be grabbed.
- **SCROLLBAR-003** — **A bar that is too short** for both arrows gives each half of itself. A triangle or a thumb that does
  not fit is not drawn.
- **SCROLLBAR-004** — **Two bars at one place** both end before the corner between them. In lists, trees, pages and pictures
  the corner is the square of THEMEDARK-126. In the Output and the Immediate window it has the color of the track, as these
  windows look like the editor. With one bar there is no corner, and the bar goes to the end, except in those two windows,
  which always have both bars (OUTPUT-022).
- **SCROLLBAR-005** — All sizes are those at 100% and grow with the scale of the screen. Bars over a text that is zoomed keep
  their size, unless the spec of the place says that they follow the zoom (COMPLETION-109).
- **SCROLLBAR-006** — **A place whose contents can be longer than the place** shows a bar as soon as they are, and none while
  everything fits. Rows and text end before the bar, which never covers them. The exceptions are menus: they keep the look
  that their own specs give them (see the list below).

### The mouse

- **SCROLLBAR-010** — **An arrow** scrolls one step with each press of the left button: one row in a list or a tree, one line
  in a text, and 19 px, the height of a row of a tree, on a page whose parts differ in height. To the side it is 12 px at
  100% everywhere, in a text too (observed there 2026-12-30), where it grows with the zoom.
- **SCROLLBAR-011** — **Beside the thumb** a press scrolls one page towards the pointer: as much as is in view, in a text less
  one line, so that a line of the page before stays in view.
- **SCROLLBAR-012** — **Holding** the button on an arrow or beside the thumb repeats the step or the page after 250 ms and then
  every 50 ms (observed 2026-12-30). It ends when the button is released, when there is nothing more to scroll to, and when the bar is
  not on the screen any more. It rests while the pointer is off the arrow, and goes on when it comes back. Pages rest as
  soon as the thumb has come to the pointer, so that they never go past it.
- **SCROLLBAR-013** — **Dragging the thumb** scrolls so that the thumb stays under the pointer, as far as the track goes. The
  drag goes on while the pointer is beside the bar or outside of the window, until the button is released.
- **SCROLLBAR-014** — **Nothing else happens**: a press on a scroll bar never changes what is selected, never moves a caret,
  and never takes the keyboard focus out of a list, a field or a menu. A press on a bar of a text gives that text the focus
  (EDITOR-137), also in the Output and the Immediate window. A menu or a list that has popped up stays open.

### Places

- **SCROLLBAR-020** — **Every place that scrolls has the bar of this spec.** The list says what each place had before
  2026-12-30, so that none is forgotten:

  | Place | Had | Has now |
  |---|---|---|
  | Editor, peek view, comparison, both directions | arrows, thumb, page | the same, and pages repeat (SCROLLBAR-012) |
  | Output and Immediate window, both directions | track and thumb | everything |
  | Trees: Solution Explorer, Test Explorer, options, Git changes, breakpoints, containers, previewed changes; both directions | track and thumb, which could be dragged | everything |
  | Lists with columns: Error List, results of searches, references, call stack, threads, variables, bookmarks, processes, modules and all others; both directions | track and thumb, which could be dragged | everything |
  | Git: changes, history, picker of branches, commit message in the details, compared commits | track and thumb, which could be dragged | everything |
  | Packages: list, details, projects, texts | track and thumb, which could be dragged | everything |
  | Options: pages and lists; project properties; startup projects; configurations and their lists | track and thumb, which could be dragged | everything |
  | Go To All, list of undo steps, questions with a list, comparison in a question, text fields with several lines, preview of a quick action, labels of breakpoints | track and thumb, which could be dragged | everything |
  | Memory profiler: pages, values, picture of what holds an object; Diagnostic Tools: graphs | track and thumb, which could be dragged | everything |
  | Diagnostic Tools: bar of the time (DIAGTOOLS-025) | track, thumb, page | everything |
  | Lists under the navigation bar (DOCWELL-046) | arrows that did not repeat, thumb, page | everything |
  | Completion list (COMPLETION-106), list of the inheritance margin (INHERIT-010) | a picture that did nothing | everything, in their own sizes |
  | Diagnostic Tools: Summary; exception window: text; Find in Files: the window and the files that were not changed; memory profiler: call bars, trail, kept snapshots; new project: both pages and the message of a failure; Test Explorer: details; Git: picker of repositories and base of a new branch; filter of a column | nothing, only the wheel | a bar when it is needed |
  | Menus and drop-down lists of choices, list of open documents, list of expressions | nothing, only the wheel | the same: DOCWELL-029 observed that there is no scroll bar, and no capture shows one in a menu |

### Agents

- **SCROLLBAR-030** — A scroll bar changes nothing that an agent could not change without it, and has no state of its own: how
  far a place is scrolled is told, and can be changed, by what the spec of the place gives agents.

## Edge cases

- **The contents get shorter or longer while the button is held**: the next step counts from where the place is then. If
  everything fits, the bar goes away and nothing is repeated.
- **The button is released outside of the window** and the window does not hear of it: the next move of the pointer without the
  button ends the drag or the repetition.
- **Very long contents**: a press costs the same however long they are (AGENTS.md rule 24).

## Out of scope

- The colors of a bar under the pointer, which no source shows.
- A menu on a press of the right button.
- Showing a map of the text in the bar.
