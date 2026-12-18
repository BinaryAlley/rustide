# ADR 0006: Agents do nothing risky that the user has not turned on

- **Status:** accepted
- **Date:** 2026-12-18

## Context

AGENTS.md rule 61 lets an agent do everything a person can do in Rustide. Some of it reaches beyond the open files and is
hard to take back, such as a commit in the user's name or a push to a server others work with. The operator decided on
2026-12-18 that agents do not push and do not commit by default, that the user has to turn this on by hand, and that a
manual will explain the risks.

## Decision

1. **A command can need a permission when an agent runs it.** The command says which one when it is registered. People
   are never asked for it: the menus, buttons and shortcuts work as always.
2. **Permissions are off by default.** An agent that runs such a command gets a result that says it did not run, which
   permission is missing and that only the user can turn it on. Nothing is started or changed.
3. **There is one place that checks**, where requests of agents are answered, whether Rustide runs with a window or
   headless. A feature does not check by itself.
4. **What agents can see does not change.** Commands that need a permission are listed for agents, with the name of the
   permission and whether it is on.
5. **No command, state or argument turns a permission on**, and an agent is told so instead of being offered a way.
6. **For now the permissions are fixed in the code as off**, in one list with a name, a default and a description each.
   They become settings (ADR 0004) together with the options window, where the user turns them on, and that window's
   commands for it are not open to agents.

The first permissions:

| Permission | Covers |
|---|---|
| Commit | making, changing or removing commits in a repository: commit, amend, merge, rebase, revert, cherry-pick, pull, reset |
| Push | sending anything to a server: push, sync, force push, pushed tags, deleting a branch on a server |

Every feature that adds something of this kind adds a permission, or puts its command under one of these, and says so in
its spec and in the manual's section on risks.

## Consequences

- An agent can prepare a commit, with its message and what is staged, and leaves the commit to the person.
- This limits rule 61 for these commands until the user turns them on.
- A permission keeps an agent that uses Rustide from doing something by itself. It is no protection against an agent that
  runs programs on the computer in another way, which the manual has to say.
