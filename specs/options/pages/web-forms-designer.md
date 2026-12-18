# Options: Web Forms Designer

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). No public documentation of these pages
was found.

## Summary

The section Web Forms Designer holds how the visual designer for web pages of the old ASP.NET Web Forms behaves. This
file is a catalog: it records what the captured pages contain and what Rustide should do with each. It decides no
behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** leave out, because Web Forms exists only in the old .NET Framework, which runs only on Windows
(operator, 2026-12-18). The tables below stay as a record.

## Requirements

### Web Forms Designer > General

**Proposal:** leave out, as the section.

- **OPTWEBFORMS-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Web Forms designer (requires restart): | Legacy Web Forms designer; Web Live Preview | radio buttons (new) | Legacy Web Forms designer | — | — | not decided |
  | same group | Web Live Preview settings | link that goes to another page (new) | — | [web-live-preview.md](web-live-preview.md) (inferred) | — | — |
  | Start pages in: | Design view; Split view; Source view | radio buttons (new) | Source view | — | — | not decided |
  | none, below a line | Assign unique IDs to new tables | check box | off | — | — | not decided |
  | none | Switch keyboard automatically | check box | on | — | — | not decided |
  | none | Split views vertically | check box | off | — | — | not decided |

  Rustide would have only one designer, so the first choice would go (proposal).

### Web Forms Designer > CSS

**Proposal:** leave out, as the section.

- **OPTWEBFORMS-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | a line that says that the choices below decide how the designer writes each kind of formatting | text | — | — | — | — |
  | none | Font and text: | list | CSS (classes) | the lists were not captured open | — | not decided |
  | none | Padding and borders: | list | CSS (classes) | as above | — | not decided |
  | none | Floating, positioning, and sizing: | list | CSS (classes) | as above | — | not decided |
  | none | Bullets and numbering: | list | CSS (classes) | as above | — | not decided |
  | none | Background: | list | CSS (classes) | as above | — | not decided |
  | none | Margins: | list | CSS (classes) | as above | — | not decided |

### Web Forms Designer > CSS Styling

**Proposal:** leave out, as the section.

- **OPTWEBFORMS-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Style Application Mode: Manual Style Application; Auto Style Application | radio buttons side by side (new) | Manual Style Application | — | — | not decided |
  | none | Only reuse classes with the prefix "auto-style" | check box | off | — | — | not decided |
  | none | Use width and height attributes for image instead of CSS | check box | off | — | — | not decided |
  | none | Use `<strong>` and `<em>` for bold and italic text | check box | on | — | — | not decided |
  | none | Use shorthand properties when generating styles | check box | on | — | — | not decided |
  | none | Change positioning to absolute for controls added using Toolbox, paste or drag and drop | check box | off | — | — | not decided |

### Web Forms Designer > Ruler and Grid

**Proposal:** leave out, as the section.

- **OPTWEBFORMS-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Ruler and Grid units: | list | pixels | the list was not captured open | — | not decided |
  | Display Grid | Spacing: | number with arrows (new) | 20 | — | — | not decided |
  | Display Grid | Line style: | list | Dashes | the list was not captured open | — | not decided |
  | Display Grid | Line color: | list of colors (new) | Gray | "Custom..." beside it opens a window for any color (inferred) | — | not decided |
  | Snapping Grid | Spacing: | number with arrows (new) | 5 | — | — | not decided |

### Web Forms Designer > View

**Proposal:** leave out, as the section. Three entries for templates of a web design product that is no longer made are
not recorded.

- **OPTWEBFORMS-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Display Items: | list of names to choose one from (new) | the first entry | 19 entries, see below | — | not decided |
  | none | Item Foreground: | list of colors (new) | Custom | belongs to the selected entry; with "Custom..." | — | not decided |
  | none | Item Background: | list of colors (new) | empty, disabled | as above; not every entry has a background (inferred) | — | not decided |

  The entries after the first three: Master Page content region, Master Page parent region, Master Page design outline,
  Layout border, Layout label, Layout border handle, Layout table border, Layout table spacer cell, Layout margin
  watermark, Layout padding watermark, Layout positioning lines, Layout site selection border, Layout UI activated
  border, Visible borders, Layout resize watermark, Style application overlay.

  In Rustide colors are theme tokens (AGENTS.md rule 23); whether a user can change single ones is decided with the page
  Fonts and Colors.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| List of colors | Ruler and Grid, View (0223, 0224) | a drop-down box, 137 × 23 and 112 × 25 px, with a small square in the color before its name; a "Custom..." button beside it |
| List of names to choose one from | View (0224) | a framed list over the width of the page, rows 15 px apart, one row selected over the whole width, with a scroll bar; the controls below belong to the selected row |
| Link that goes to another page | General (0220) | looks like a link |
| Radio buttons | General, CSS Styling (0220, 0222) | as in [text-editor-xaml.md](text-editor-xaml.md); on CSS Styling the two stand side by side |
| Number with arrows | Ruler and Grid (0223) | as in [text-editor-xaml.md](text-editor-xaml.md); 137 × 23 px |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
