# ADR 0005: Rustide runs the Git program installed on the user's computer

- **Status:** accepted
- **Date:** 2026-12-18

## Context

The Git tooling has to read and change repositories exactly as the user's other Git programs do, with their
configuration, hooks, signing and credentials. Git is licensed under the GPL. AGENTS.md rule 17 allows copyleft tools as
separate processes in development and tests, and forbids linking, bundling or shipping them; it does not say whether
the finished program may run one the user has installed.

## Decision

The operator decided on 2026-12-18 that it may, for Git:

1. Rustide runs the `git` found on the user's computer as a separate process, through its documented command line and
   its output formats made for programs.
2. Git is not linked, bundled, shipped or downloaded by Rustide, and its source code is not read or copied. The rest
   of rule 17 is unchanged, and this decision covers no other program.
3. Where Git is missing or too old, the Git features say so and how to get it, and the rest of Rustide works (rule 60).
4. Git handles credentials through the helpers the user has set up. Rustide does not store or log them.

A permissively licensed library may do part of the work where it is faster, such as reading status. Such a choice is
made in the crate that talks to Git and nowhere else depends on it.

## Consequences

- Repositories behave the same in Rustide and on the command line.
- The Git features need an installed Git and have to cope with different versions of it.
- Every operation starts a process, so it runs in the background and its cost has to be measured (rules 24 and 46).
