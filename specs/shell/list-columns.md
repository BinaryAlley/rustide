# Columns of lists

Observed in: none of this; what other specs say of columns is named with them
Observer: none; written for the implementation, 2026-12-24
Sources: the documentation of the Error List and the Test Explorer, which says that headings can be dragged

## Summary

Tool windows that list things with several properties draw them in columns with a heading over each. This spec holds what
all of these lists have in common when the user arranges their columns. The spec of each window says which columns it
has, how wide they are at first and which of them can be hidden, and refers to this one for the rest. All of it was
asked for by the operator, 2026-12-24.

## Requirements

- **LISTCOL-001** — **Widths.** Dragging the line between two headings changes the width of the column at its left and
  of no other, as FINDFILES-074 describes for the results of Find in Files, down to the narrowest width that the column
  can have. When the columns need more room than there is, the list scrolls to the side. A column that has a narrowest width
  of its own keeps it in a list whose columns are not for the user to arrange too (decision, 2026-12-30).
- **LISTCOL-002** — **Order.** Dragging a heading to another place moves its column there, with everything in it. The
  drag begins when the pointer has gone a few pixels from where the button was pressed; the heading is lit from then on.
  The column lands before the heading whose left half the pointer is over, after the one whose right half it is over,
  and first or last beyond the headings; how high or low the pointer is does not matter (decision). The columns change
  places only when the button is released.
- **LISTCOL-003** — **Mark.** While a heading is dragged, an upright line in the accent color stands where the column
  would land. There is none where the column would stay in its place, and releasing there changes nothing (decision; no
  capture shows a heading being dragged).
- **LISTCOL-004** — **A press without a drag** still is a click: it sorts, where the list sorts by a click on a heading.
  A drag never sorts, also when it ends on the heading where it began.
- **LISTCOL-005** — **Esc** gives up the drag of a heading, as other drags (DOCK-059): the columns keep their order, and
  releasing the button afterwards neither moves nor sorts. The drag of a line ends where it is.
- **LISTCOL-006** — **The column that takes the rest** of the width stays the one that does, wherever it stands
  (decision).
- **LISTCOL-007** — **Hidden columns** keep their place in the order. A column that is moved lands directly before the
  shown column at its right, and at the very end when there is none (decision).
- **LISTCOL-008** — **Lock column widths**, where a list has it, locks the widths and not the order (decision).
- **LISTCOL-009** — **A list with a strip for groups** at its left (GODEF-017) keeps its first column in the first
  place: the strip, the expanders and the names of the groups belong to it, and the names would be cut off in a narrow
  column. It cannot be dragged, and no other column lands before it (decision).
- **LISTCOL-010** — **Remembered.** Widths and order are kept for the IDE in one setting of the list (AGENTS.md rule 57),
  together with what else the user arranged. A setting that was kept without an order means the order of the list. An id
  in it that the list does not have, or a second time, counts for nothing. A column that the kept order does not name
  stands behind the one that it follows in the list's own order, or first when it follows none.
- **LISTCOL-011** — **Commands.** Each list has two, which work without a window (AGENTS.md rule 22) and are harmless
  for agents, since they change only how a list looks:

  | Command | Arguments |
  |---|---|
  | `<list>.move-column` | `column`, the id of a column, and `before`, the id of the column that it lands before; left out, it means the last place |
  | `<list>.set-column-width` | `column` and `width`, in pixels, a number from 0 to 10000 |

  A width below the narrowest that the column can have gives it that one, as dragging does. Unlike dragging, the command
  leaves the column that takes the rest as it is, unless it names that column: then the column has the width from the
  command and takes the rest no longer. While the widths are locked, `set-column-width` is refused. An unknown column, a
  missing argument, a width that is no such number and a move that LISTCOL-009 rules out are refused with a message, and
  nothing changes. An empty `before` is not one that was left out: it names no column, and is refused.

  A window that shows one of several tables has the two commands once, for the columns of all of them. They change what
  is kept, whichever table is shown, and a column cannot be moved before one of another table.
- **LISTCOL-012** — **State.** The state of the window lists the columns in the order shown, and in `columnWidths` how
  wide each shown column is, by its id, in whole pixels. The column that takes the rest has `null` for as long as it
  does: its width depends on how the window is drawn, so also on rows that an agent may not be given (TASKLIST-072).
- **LISTCOL-013** — **Cost.** The order is worked out once for a frame, not for each row (AGENTS.md rule 24).
- **LISTCOL-014** — **A sentence in place of rows** stands in the middle, near the top. In a list that is narrower than
  the sentence it breaks into lines, so that neither its beginning nor its end is cut off (decision, 2026-12-25).

## Edge cases

- A list with one column has nothing to move.
- When the pointer leaves the window and the button is released unseen, the drag of a heading is given up.

## Out of scope

- A double-click on the line between two headings.
- Scrolling to the side by itself while a heading is dragged to the edge of the list.
- Tables that are not the shared list: the grid of the Configuration Manager (BUILDCONFIG-031), the history of the Git
  Repository window (GITHISTORY-030) and the list view of Git Changes (GITCHANGES-081).
