# Options: Code Coverage

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: three operator-provided captures of the page (not kept in the repository); the license and the public pages of
the extension are in [../../test/code-coverage.md](../../test/code-coverage.md). What its options do is from its readme
file.

## Summary

The section holds when code coverage is taken, what is included, how it is shown in the editor and what the window
lists. In the product it comes from an installed extension, as one long page; in Rustide it belongs to the built-in
feature of [../../test/code-coverage.md](../../test/code-coverage.md) (operator, 2026-12-18). What the settings do,
their names and which of them an agent may change is in the feature's spec; this file says what stands on the page.

**How to read the tables.** Rows are in the order of Rustide's page; its groups and labels are ours. "Value seen" is the
value in the captures; it is the operator's, and not always the product's default. "—" means that nothing is known or
nothing is to be said. Choices of a list are given only where a capture shows them or the public documentation names
them (marked "documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under
"New kinds of controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting
that is indented below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide
would use for the value ("grid" in brackets says so), and an asterisk after a value means that it is bold, which such
grids use for values that differ from the default (inferred).

**Proposal:** keep, as a section of its own named "Code Coverage", in the place its name gives it in the alphabet: after
Cloud and before Container Tools. In the product it stands between F# Tools and the section for a code hosting service.
The one page with about seventy options becomes four pages. Options that only make sense for one collector, or for
running all tests a second time, are left out or made general.

## Requirements

### Code Coverage > General

**Proposal:** keep.

- **OPTCOVERAGE-001** (stage: each setting with its requirement) — The page holds these settings; the last column names
  the requirement:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Requirement |
  |---|---|---|---|---|---|---|
  | Runs | Take code coverage when tests run | check box (grid) | on * | — | — | COVERAGE-004 |
  | Runs | Also when tests fail | check box (grid) | on * | depends on the first | off prevents it | COVERAGE-007 |
  | Runs | Only for runs with more tests than | number | 0 * | depends on the first; 0 or more | runs coverage by the number of tests | COVERAGE-008 |
  | Files | Folder for results in the solution's folder: | text box | empty | a name; empty keeps them outside the solution | makes the files visible in a folder of the solution | COVERAGE-081 |
  | Files | Folder with another version of the collector: | text box with "Browse..." | empty | for the user only (OPTIONS-081) | for functions that the version that comes with it does not have | COVERAGE-111 |
  | Window | Show the toolbar of the Code Coverage window | check box (grid) | on * | documentation: needs a restart; not in Rustide | — | COVERAGE-052 |

### Code Coverage > Editor Marks

**Proposal:** keep.

- **OPTCOVERAGE-002** (stage: each setting with its requirement) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Requirement |
  |---|---|---|---|---|---|---|
  | none | Show coverage in the editor | check box | on * | everything else on this page depends on it | off removes all marks | COVERAGE-024 |
  | none | After an edit, find the code that is affected: | list | with the language services * | with the language services; by its text only. The captured option has "off" as a third choice, which the check box above replaces | the second if typing becomes slow | COVERAGE-042 |
  | none | In Razor files, mark only code written there | check box (grid) | off * | — | leaves out lines whose code the compiler adds | COVERAGE-046 |
  | Indicator margin | Show in the indicator margin | check box as a heading | on * | — | — | COVERAGE-024 |
  | Indicator margin | Covered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Indicator margin | Partially covered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Indicator margin | Uncovered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Indicator margin | Changed code | check box (grid) | off * | — | code that was measured and changed since | COVERAGE-045 |
  | Indicator margin | New code | check box (grid) | off * | — | lines added since the last run | COVERAGE-045 |
  | Indicator margin | Code that is not included | check box (grid) | off * | — | — | COVERAGE-045 |
  | Scroll bar | Show in the scroll bar | check box as a heading | on * | — | — | COVERAGE-024 |
  | Scroll bar | Covered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Scroll bar | Partially covered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Scroll bar | Uncovered lines | check box (grid) | on * | — | — | COVERAGE-024 |
  | Scroll bar | Changed code | check box (grid) | off * | — | code that was measured and changed since | COVERAGE-045 |
  | Scroll bar | New code | check box (grid) | off * | — | lines added since the last run | COVERAGE-045 |
  | Scroll bar | Code that is not included | check box (grid) | off * | — | — | COVERAGE-045 |
  | Colored lines | Color the lines | check box as a heading | off * | — | — | COVERAGE-027 |
  | Colored lines | Covered lines | check box (grid) | on * | — | — | COVERAGE-027 |
  | Colored lines | Partially covered lines | check box (grid) | on * | — | — | COVERAGE-027 |
  | Colored lines | Uncovered lines | check box (grid) | on * | — | — | COVERAGE-027 |
  | Colored lines | Changed code | check box (grid) | off * | — | code that was measured and changed since | COVERAGE-045 |
  | Colored lines | New code | check box (grid) | off * | — | lines added since the last run | COVERAGE-045 |
  | Colored lines | Code that is not included | check box (grid) | off * | — | — | COVERAGE-045 |

  The colors are on Environment > Fonts and Colors (COVERAGE-090).

### Code Coverage > Included Code

**Proposal:** keep, with one pair of lists for all collectors.

- **OPTCOVERAGE-003** (stage: each setting with its requirement) — The page holds these settings. Every captured list is
  kept as a kind of entry:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Requirement |
  |---|---|---|---|---|---|---|
  | none | Include: | list with columns, and adding, changing and removing rows | all lists empty | kind: assembly, type, member, attribute, file, company, public key; a pattern for each | empty includes everything | COVERAGE-062 |
  | none | Exclude: | as above | all empty but two, for attributes and for files, which were not opened | as above | wins over the list above | COVERAGE-061, COVERAGE-062 |
  | none | Include the test projects | check box (grid) | on * | — | — | COVERAGE-063 |
  | none | Include only projects that the test projects refer to | check box (grid) | off * | — | adds them to the list of what is included | COVERAGE-064 |
  | none | If a test project has run settings for coverage, use only those | check box (grid) | on * | — | off fills in from this page what they leave open | COVERAGE-066 |

  The kinds come from these captured lists: assemblies by name for all collectors; assemblies and types by an
  expression, attributes and files for two of the collectors; and for a third one, by regular expressions, assemblies by
  path, companies, public keys, members, attributes and source files.

  A line of text under the lists says that a file in the solution can add to them (COVERAGE-065).

### Code Coverage > Report

**Proposal:** keep.

- **OPTCOVERAGE-004** (stage: each setting with its requirement) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Requirement |
  |---|---|---|---|---|---|---|
  | List of classes | Hide what has no code that can run | check box (grid) | on * | — | classes, namespaces and assemblies | COVERAGE-058 |
  | List of classes | Hide what is not covered at all | check box (grid) | off * | — | as above | COVERAGE-058 |
  | List of classes | Hide what is fully covered | check box (grid) | off * | — | as above | COVERAGE-058 |
  | List of classes | Show classes with their namespace | check box (grid) | on * | — | off shows the short name | COVERAGE-059 |
  | List of classes | Namespace: | list | always in full * | depends on the one above; documentation: always in full; never; not while grouped by namespace; without the part the group shows | — | COVERAGE-059 |
  | Risk hotspots | Cyclomatic complexity above: | number | 30 * | 0 or more | methods above it are listed | COVERAGE-071 |
  | Risk hotspots | Crap score above: | number | 15 * | 0 or more | as above; in the product for one collector only | COVERAGE-071 |
  | Risk hotspots | NPath complexity above: | number | 200 * | 0 or more | as above | COVERAGE-071 |

### Left out

Each of these options of the captured page gets no setting (decision):

| Option, in our own words | Value seen | Why |
|---|---|---|
| A choice whether the colors of one edition of the product are used | on | colors are theme tokens (COVERAGE-090) |
| A choice whether the collector of the product's maker is used: yes, no, or only with run settings | yes | which collector is used is not for the user to know; what "yes" brings, results from the same run, always holds (COVERAGE-002) |
| Headings of the table that stay in view | off | they always stay (COVERAGE-053) |
| Whether switching coverage off also stops measuring | on | off always means off (COVERAGE-004) |
| Measuring at the same time as the tests, in a second run | off | there is no second run (COVERAGE-002) |
| Leaving copied assemblies beside the build output, for tests that depend on their path | off | nothing is copied; tests run where they were built (COVERAGE-011) |
| A folder into which the tools are copied | empty | Rustide keeps its tools in a place of its own |
| Three ways to use one's own installation of one collector's command | off, off, empty | that command only serves a second run; for another version there is one setting (COVERAGE-111) |
| Path, way of registering, target and arguments of a collector for the old .NET Framework | empty, default, empty, empty | that collector runs only on Windows and is no longer developed (code-coverage.md, open question 3) |

## Out of scope

- What the settings do: [../../test/code-coverage.md](../../test/code-coverage.md).
