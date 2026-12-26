# Reading long state in parts

How an agent reads a state that holds a long list, such as the rows of Solution Explorer. This is about Rustide's own
automation (AGENTS.md rules 61 to 63), which the product does not have, so nothing here was observed: every requirement
is a decision of this project.

## Why

Reading Solution Explorer with 111,001 rows held the UI thread for 731 ms and made an answer of 28.6 MB, and answers
over 16 MiB are refused. An agent has to be able to read any row a human can scroll to, without the human noticing.

## Requirements

### Which states

- **LONGSTATE-001** — A state can be registered as **long**: it then has one list that is read in parts, and other
  fields that every answer holds in full. Every feature with a list that can grow with the solution registers its state
  this way; there is one mechanism for all of them (AGENTS.md rule 58).
- **LONGSTATE-002** — `solution-explorer.tree` is a long state. Its list is `rows`, for the full tree and for the
  results of a search alike. So is `symbol-results.window`, whose list is `locations` (GODEF-014, 2026-12-24). And `debug.call-stack`, whose list is `frames`
  (DEBUGRUN-116, 2026-12-25). And `new-project.kinds` and `new-project.creations`, whose lists are `kinds` and `creations` (NEWPROJ-092, NEWPROJ-093, 2026-12-26).
  And `comparison.active`, whose list is `differences` (COMPARE-101, 2026-12-26).
- **LONGSTATE-003** — All other states are read as before: whole, and without arguments.

### Asking for a part

- **LONGSTATE-010** — A read of a long state takes two optional whole numbers: `start`, the position of the first item,
  counted from 0, and `count`, the most items to return.
- **LONGSTATE-011** — Without `start` the part begins at 0. Without `count` it holds up to 200 items.
- **LONGSTATE-012** — An answer never holds more than 1,000 items. A larger `count` is answered with 1,000 items and is
  not an error, because the answer says how many it holds. A `count` of 0 returns no items and the other fields.
  When long items would make the answer too large to send, it holds fewer, but at least one, so that reading on from
  there gives every item (decision, 2026-12-19). Too large is a list of more than 4 MiB as text; an item that is larger by itself is given with its long
  texts cut off at 1 MiB in all, and says so with `isCutOff` (decision, 2026-12-25). This holds for every long state, by the one mechanism.
- **LONGSTATE-013** — A `start` at or past the end returns no items and is not an error: the list may have become
  shorter since the last read.
- **LONGSTATE-014** — A `start` or `count` that is not a whole number of 0 or more is refused with a message that names
  the argument. So is either of them on a state that is not long, and so is any other argument.

### The answer

- **LONGSTATE-020** — Next to the list, the answer holds the number of items the whole list has and the position of the
  first item returned. For `solution-explorer.tree` these are `rowCount` and `firstRow`, for `symbol-results.window`
  `locationCount` and `firstLocation`. The position is the `start` that was asked for, also when no items are returned.
- **LONGSTATE-021** — All fields of one answer belong to the same moment. Between two reads the list may change; an
  agent that reads several parts compares `rowCount`, and for Solution Explorer also `search`, and starts again when
  they differ.
- **LONGSTATE-022** — `solution-explorer.tree` also holds `selectedRow`, the position in the whole list of the selected
  row, or null when nothing is selected or the selected item is not among the rows shown, so that an agent can read the
  part around it.
- **LONGSTATE-023** — The items themselves are the same as before, in the order a human sees them from top to bottom.

### Speed

- **LONGSTATE-030** — The work on the UI thread for one read depends on the number of items returned, not on the length
  of the list, the number of nodes in the solution or the position of the part (AGENTS.md rules 24 and 63).

### MCP

- **LONGSTATE-040** — The list of states says which ones are long. The tool of a long state is generated with the
  optional arguments `start` and `count`, and its description says how many items an answer holds when `count` is left
  out and at most. The tools of other states have no arguments (AGENTS.md rule 62).
- **LONGSTATE-041** — Both arguments can be given as JSON numbers, where `5.0` counts as 5, or as text that holds only
  the digits 0 to 9; leading zeros are ignored, and a sign or a space is refused. A number too large for the program to
  hold is refused as LONGSTATE-014 says.

## Out of scope

- The text of open documents, which is returned whole. A very large file can meet the same limit; it can use this
  mechanism later.

## Open questions

None.
