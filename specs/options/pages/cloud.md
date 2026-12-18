# Options: Cloud

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/dotnet/azure/sdk/authentication/local-development-dev-accounts.

## Summary

This section, whose captured name is that of one vendor's cloud, holds the account that programs under development use
to sign in to cloud services. This file is a catalog: it records what the captured pages contain and what Rustide should
do with each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into
requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** make general; in the tree in red until something uses it (operator, 2026-12-18). The section is
"Cloud", with one page "Accounts": the cloud services of any vendor that an installed extension of Rustide supports, and
which account of each is used while debugging. Until there is such a service, the page is empty (OPTIONS-032).

## Requirements

### Cloud > Accounts

**Proposal:** make general; in the tree in red until something uses it. The captured page is called Account Selection
and serves one vendor.

- **OPTCLOUD-001** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | a sentence on what the account is used for, and a link to the manual | text and link | — | — | — | — |
  | none | Choose an account: | account picker (new) | left out: private | one for each cloud service; its last entry signs in with another account | programs started from the IDE sign in with it | not decided |

  Rustide itself must not store a password or token; like for Git, signing in belongs to a helper of the service
  (GITBASE-040). The setting is for the user only (OPTIONS-081, proposal).

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Account picker | Account Selection (0181) | a wide drop-down box, 192 × 44 px, with a picture and the name of the account, or "Sign in..." with a figure and a green plus |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
