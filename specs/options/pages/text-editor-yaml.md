# Options: Text Editor > YAML

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). No public documentation of the page was
found.

## Summary

The group YAML in Text Editor has a single page, about checking YAML files for mistakes. This file is a catalog: it
records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each
page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because YAML files are part of most repositories.

## Requirements

### Text Editor > YAML > General

**Proposal:** keep, without the entry for one vendor's build service in the list.

- **OPTYAML-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | YAML validation | check box | on | — | — | not decided |
  | Ignore YAML validation for these files and glob patterns | (the list) | list to edit (new) | four patterns | buttons Add and Remove; Remove is disabled without a selection | — | not decided |

  The patterns seen cover both spellings of the ending, for example `deployment.y?(a)ml`, `ingress.y?(a)ml` and
  `secrets.y?(a)ml`; these three stand for files of a container cluster. The fourth, for the build service, is left out
  of the proposal.

  What Add does, whether it opens a window or a new row, was not captured.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| List to edit | General (0171) | a framed white list, here 678 × 300 px, one pattern in each row, rows 21 px apart; at its right, 6 px away, buttons of 92 × 19 px, 25 px apart |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
