# Options: Container Tools

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/containers/container-tools-configure and
https://learn.microsoft.com/en-us/visualstudio/containers/view-and-diagnose-containers.

## Summary

The section Container Tools holds how Rustide works with programs that run in containers, and how it shows containers
and images. This file is a catalog: it records what the captured pages contain and what Rustide should do with each. It
decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of
its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, because containers are common to all platforms. Say "the container runtime" instead of one product's
name, so that others work too; newer documentation does the same.

## Requirements

### Container Tools > General

**Proposal:** keep, in the wording of the section's proposal.

- **OPTCONT-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | General | Install the container runtime if needed | list (grid) | Prompt me | Prompt me is the default (documentation); the list was not captured open | — | not decided |
  | General | Start the container runtime if needed | list (grid) | Never * | Prompt me is the default (documentation) | — | not decided |
  | General | Trust ASP.NET Core SSL certificate | list (grid) | Prompt me | also Never (documentation) | without trust, web requests over HTTPS can fail | not decided |

  Newer versions also have a choice of the runtime, with "Auto" (documentation); Rustide needs it from the start
  (proposal).

  All three decide about questions, so they are for the user only (OPTIONS-081, proposal).

### Container Tools > Single Project

**Proposal:** keep, with the cloud sign-in made general.

- **OPTCONT-002** (stage: its own round) — The page is for projects with one container:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Container Warmup | Pull required images on project open | check box (grid) | on | — | downloads them in the background, so that they are there when the program is run | not decided |
  | Container Warmup | Pull updated images on project open | list (grid) | .NET Core Projects | this is the default (documentation); the list was not captured open | for which projects newer images are looked for | not decided |
  | Container Warmup | Remove containers on project close | check box (grid) | on | — | — | not decided |
  | Container Warmup | Run containers on project open | check box (grid) | on | — | creates them ahead, so that starting is quicker | not decided |
  | Debugging | Run a service in containers to enable cloud sign-in | check box (grid) | on | — | passes the user's sign-in to the program in the container | not decided; made general, see [cloud.md](cloud.md) |
  | Debugging | Run a service in containers to enable Hot Reload | check box (grid) | on | — | only for running without the debugger | not decided |

  In Rustide, opening a solution must not start programs unless the user has agreed (proposal), so the two that run
  something on opening need a closer look in their round. The cloud sign-in can put credentials into logs
  (documentation) and is for the user only (OPTIONS-081, proposal).

### Container Tools > Containers Window

**Proposal:** keep.

- **OPTCONT-003** (stage: its own round) — The page is about the tool window that lists containers and images:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | General | Confirm before pruning containers | check box (grid) | Always | the list was not captured open; newer versions have a check box (documentation) | pruning removes all that are not used | not decided |
  | General | Confirm before pruning images | check box (grid) | Always | the list was not captured open; newer versions have a check box (documentation) | — | not decided |
  | General | Confirm before removing a container | check box (grid) | Always | the list was not captured open; newer versions have a check box (documentation) | — | not decided |
  | General | Confirm before removing an image | check box (grid) | Always | the list was not captured open; newer versions have a check box (documentation) | — | not decided |
  | General | Confirm before running large number of images | check box (grid) | Always | the list was not captured open; newer versions have a check box (documentation) | asks before more than 10 are started at once | not decided |
  | General | Display string format to use in the Containers window | text box (grid) | empty | can hold {ContainerName}, {ImageName}, {ProjectName} and {ContainerID} (documentation) | how an entry is named | not decided |
  | General | Group containers by the Compose project | check box (grid) | Always | as the first | — | not decided |

  The five questions protect the user, so they are for the user only (OPTIONS-081, proposal).

### Container Tools > Docker Compose

**Proposal:** keep; proposed name "Compose".

- **OPTCONT-004** (stage: its own round) — The page is for solutions that run several containers together. It has the
  same settings as Single Project, with values of its own:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Container Warmup | Pull required images on project open | check box (grid) | on | — | downloads them in the background, so that they are there when the program is run | not decided |
  | Container Warmup | Pull updated images on project open | list (grid) | .NET Core Projects | this is the default (documentation); the list was not captured open | for which projects newer images are looked for | not decided |
  | Container Warmup | Remove containers on project close | check box (grid) | on | — | — | not decided |
  | Container Warmup | Run containers on project open | check box (grid) | on | — | creates them ahead, so that starting is quicker | not decided |
  | Debugging | Run a service in containers to enable cloud sign-in | check box (grid) | on | — | passes the user's sign-in to the program in the container | not decided; made general, see [cloud.md](cloud.md) |
  | Debugging | Run a service in containers to enable Hot Reload | check box (grid) | on | — | only for running without the debugger | not decided |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
