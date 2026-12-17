# Solution Explorer search box

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer ;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio

## Summary

The search box sits between Solution Explorer's toolbar and its tree. A user types part of a file or node name to
narrow the tree down to matching nodes, which is the fastest way to find a file in a large solution. The captures
show only the empty box; most of its behavior is still to be observed.

## Requirements

- **SESEARCH-001** — The search box spans the full width of the tool window, directly below the toolbar and directly
  above the tree.
- **SESEARCH-002** — When empty, the box shows the placeholder text "Search Solution Explorer (Ctrl+;)", left-aligned.
- **SESEARCH-003** — A magnifying glass glyph sits at the right end of the box, followed by a small downward-pointing
  triangle that opens the search options.
- **SESEARCH-004** — Pressing Ctrl+; anywhere in the IDE moves keyboard focus to the search box (public documentation
  and the placeholder's shortcut text).
- **SESEARCH-005** — The search options dropdown offers two options, "Search within file contents" and "Search within
  external items" (public documentation). (Whether they are checkable toggles is an open question.)
- **SESEARCH-006** — The box has a one-pixel border and a fill slightly lighter than the tool window background (see
  Measurements).

## Icons

| Glyph | Metaphor and dominant colors |
|---|---|
| Search | A light gray magnifying glass, handle to the lower left. |
| Options | A small gray filled triangle pointing down. |

## Measurements

Display scaling of the captures is unknown; sizes are image pixels as measured.

| Item | Value | How measured |
|---|---|---|
| Box height | 21 px including the border | pixel column, docked and floating captures |
| Box inset from the tool window's sides | about 2 px | pixel row |
| Placeholder text inset from the box's left edge | about 5 px | pixel row |
| Box fill, Dark | #383838 | pixel sample |
| Box border, Dark | #424242, 1 px | pixel sample |
| Placeholder text, Dark | brightest sample #D6D6D6 (subpixel antialiasing; may be dimmer in fact) | pixel sample |
| Magnifier glyph, Dark | #D6D6D6 | pixel sample |
| Options triangle, Dark | #919191 | pixel sample |

## Edge cases

None observed.

## Out of scope

- Searching inside file contents needs file indexing; whether it is in milestone 1 is an operator decision.

## Open questions

1. How does the box look while focused (border color, caret)? Please capture it focused, empty and with text.
2. Does the tree filter as you type, and after what pause? Or only on Enter?
3. What is matched: node names only, or full paths too? Is matching case-insensitive? Substring or prefix?
4. How are matches shown: only matching nodes plus their parents? Is the matching part of the name highlighted, and in
   what color? Please capture a search with several matches in nested folders.
5. How is a search with no matches shown?
6. How is the search cleared: a clear (×) button that replaces the magnifier, Esc, or both? What does Esc do when the
   box is already empty?
7. When the search is cleared, does the tree go back to its previous expanded state and selection?
8. Are the two search options checkable toggles, and are they remembered?
9. With a very large solution, does the box show progress while searching?
10. Does Down Arrow in the box move focus into the results?
