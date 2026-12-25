# ADR 0006: MCP and dangerous actions are off until the user turns them on

- **Status:** accepted
- **Date:** 2026-12-18

## Context

AGENTS.md rule 61 lets an agent do everything a person can do in Rustide. Some of it cannot be taken back, or reaches
beyond the open files. The operator decided on 2026-12-18 that every dangerous action is off by default for agents, in
all of Rustide, and that only the user turns it on, by hand. MCP itself has a main switch
that is off by default as well.

## Decision

0. **MCP is off until the user switches it on.** Until then Rustide opens no port, publishes no endpoint and answers no
   agent, with a window, attached or headless; this limits ADR 0002. While it is on, an icon in the status bar always
   shows it. Switching it on allows no dangerous action, and switching it off turns all of them off again.
1. **What is dangerous.** An action is dangerous when at least one of these holds, and when in doubt it is:
   - it cannot be undone in Rustide;
   - it can cause harm: to the user's files, accounts, computer or money, or to other people, such as by sending
     something to a server or by running a program;
   - it is one that asks the user before it goes on.
2. **Every dangerous command needs a permission when an agent runs it.** The command names it when it is registered, or
   names it for some values of its arguments only, such as the answer Don't Save of the save prompt. A command that does
   two dangerous things needs both permissions. People are never asked for one.
3. **All permissions are off by default.** Without it, the agent's command does not run. Its result says so, names the
   permission and says that only the user can turn it on. Nothing is started, changed or asked, and the check comes
   before any other.
4. **Questions.** An agent can read every question Rustide asks the user and can always answer it with Cancel. An answer
   that goes on with something dangerous needs the permission of that action. The question of Enable All is the one
   exception: an agent can neither open nor answer it, not even with Cancel.
5. **One list, one check.** The permissions are in one list, to which every feature adds its own, each with a name, a
   description of the risk and the default off. The check is in the one place that answers agents, with a window or
   headless. A feature never checks by itself. The check of the folders an agent may use belongs to the same place. Until
   now it is in `rustide-cli` (`path_policy.rs`), which the agent starts itself and can go around by connecting directly;
   it moves into the Rustide that carries the command out.
6. **Agents see it.** The description of a command names its permissions and whether they are on. What agents can read is
   not limited by this, with one exception, which the operator decided on 2026-12-23: sensitive content. That is content
   that can hold secrets and does not come from the folders the agent may use, such as the environment values, the
   details and the logs of a container. A feature that shows such content names a permission for reading it. Like every
   permission it is off by default and only the user turns it on (points 3 and 7). While it is off, an agent gets none
   of that content, by any state, command result or copy, and is told that something is withheld and which permission
   it needs. The feature asks the one list of point 5 whether the permission is on and keeps no switch of its own. The
   user's own window always shows everything.
7. **Agents cannot turn one on.** No command, argument, state, question or file access open to agents does. Besides
   harmless commands and those that need a permission there is a third kind, **user only**, which never runs for an
   agent and which no permission allows: the commands of the options window and of its MCP section.
   Rustide's configuration folder, where the settings are (ADR 0004), is closed to every command an agent runs.
8. **No command slips through.** A test holds the list of all commands, each marked as harmless or with its permissions.
   A new command fails that test until someone has decided which it is.
9. **Where the user turns them on.** The options window gets an MCP page with a section Dangerous Actions: one check box for each permission with its description, and Enable All for convenience, which asks once and lists the risks; single check boxes do not
   ask. The choices are settings (ADR 0004). Until
   that window exists, all permissions are fixed in the code as off.

The first permissions. More come with the features that need them:

| Permission | Covers |
|---|---|
| Discard Unsaved Work | Don't Save in the save prompt, undoing uncommitted changes, dropping a stash, clearing text that cannot be brought back, such as the build output |
| Exit Rustide | closing the program the user works in |
| Delete Files | deleting files and folders, replacing a file that exists with another, removing projects, removing build configurations |
| Rename and Move Files | renaming and moving files, folders and projects, taking files out of a project |
| Change Closed Files | replacing text in files that are not open |
| Commit | making, changing or removing commits: commit, amend, merge, rebase, revert, cherry-pick, pull, reset, deleting a branch |
| Push | sending anything to a server: push, sync, force push, pushed tags, deleting a branch on a server |
| Open Solutions | opening and closing a solution, project, folder or workspace, and loading projects, also again or with their dependencies, and unloading them. Choosing another configuration or platform loads the solution again, so it counts, and so does evaluating a project after an agent wrote a file that the build reads |
| Run Programs | building, running, testing and debugging, restoring or installing packages, opening a terminal, opening a web address that a package or project chose |
| Read the Clipboard | pasting, and every other way to learn what the user copied, also in other programs |

Editing open documents and saving them are harmless in this sense: both can be taken back with Undo.

Opening a solution is dangerous because a solution can run commands (operator, 2026-12-18). A solution that the user
names when setting the agent up, on the command line of `rustide-cli mcp`, is the user's own choice and is opened without
the permission. The permission says nothing about the solution a person has opened, in which agents may work.

## Consequences

- An agent can prepare dangerous work and leaves the last step to the person, for example a commit with its message and
  staged files.
- This limits AGENTS.md rule 61 until the user turns a permission on, and an agent cannot build by default.
- A permission limits what agents do through Rustide. It is no protection against an agent that runs programs on the
  computer in another way. The user manual says so in its section on risks, which describes every permission.
