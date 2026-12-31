# Rustide

For as long as there have been programmers, they have written code in one window, compiled it in a second one, and hunted for bugs with print statements in a third.

What if one program did all of it?

I know how that sounds. But I built it. I call it an "integrated development environment". It is for .NET, it is written in Rust, and it runs on Linux, Mac and Windows.

![Rustide with a solution of 77 projects open](docs/images/overview.png)

That is a solution with 77 projects. Yes, all in one window. Yes, you can scroll.

Below are some things it can do. The screenshots are real. I had to take them, because nobody believed me.

## You can look inside a method without going there

Say you are reading code and it calls something you don't know. Until today you had to go and find that file, read it, and then remember where you came from.

Now you press a key and the other file opens *between two lines of the one you are reading*. And if that code calls something you don't know either, you do it again, right there. The two small dots at the top are the way back.

![A definition opened from inside another definition, between two lines of a third file](docs/images/peek-definition.png)

I have not found out how deep it goes. I stopped when I forgot what I was looking for.

## You can see two files at the same time

I was told that one file is enough for anybody. Here are several, in groups, and one of them is split so that you see its top and its bottom at once. If you own a second monitor, you can drag a file onto it.

![Files in groups, one of them split](docs/images/document-groups.png)

## It knows who calls you

Above every method there is a small number. That is how many places use it. Click it and you get the places.

![The list of places that use a method, each with its line of code](docs/images/references.png)

People used to delete a method and wait to see who complained.

## You can stop time

Click beside a line, and the program freezes when it gets there. Every variable is lying around for you to look at. Then you let it take one step, and look again.

![A program stopped at a line, with its variables](docs/images/debugging.png)

You can still use print statements if you miss them.

## You can watch your memory fill up

The runtime sorts your objects by how long they have survived. It calls the groups generations. Here they are, live, while the program runs:

![The heap by generation while a program runs](docs/images/memory-timeline.png)

Take a snapshot, and every object in there is counted, weighed and sorted. This program has 789,620 of them. It stood still for 168 milliseconds while they were counted.

![What stands out in a snapshot: the largest types, the largest holders, and how full the heap is](docs/images/memory-overview.png)

You can also ask who is holding on to all of it. The answer is a chart made of rings, and you can click your way into it until you reach the culprit.

![A ring chart of what holds the memory](docs/images/memory-dominators.png)

Take a second snapshot later and compare the two. Whatever is new and should not be there is your leak.

![Two snapshots compared](docs/images/memory-comparison.png)

And this is not another program that you have to buy. It is a tab.

## It tells you what your tests forgot

Above a method you also see how many of its tests pass. This solution has 34,105 tests. I ran 11,094 of them for the picture and went to get a coffee.

When they are done, there is a colored line beside your code. Green has been tested. Red has never been run by any test. Orange went one way at a fork in the road and never the other.

![Code with green, orange and red marks beside it, and the coverage of each project below](docs/images/tests-and-coverage.png)

The first time you do this to your own project is not pleasant.

## It remembers what your file looked like before you broke it

Rustide speaks Git. You see both versions next to each other, and you can take back a single change and keep the rest.

![Two versions of a file side by side](docs/images/comparison.png)

It also remembers everything else you ever did, and draws it. Each line is a branch. You can watch them split up, run side by side for a while and find each other again. Click a commit and it tells you what you were thinking that day, and which files paid for it.

![Branches splitting and merging, with one commit opened](docs/images/history.png)

## Other things that turned out to be possible

- It finishes your words for you, and is usually right about which one you meant.
- It underlines mistakes while you make them.
- Rename something in one place, and it is renamed everywhere.
- It installs NuGet packages.
- Close it in the evening, open it in the morning, and everything is where you left it, down to the folders you had open.
- An AI agent can use it too, over MCP, with the same buttons that you have. That is off until you switch it on, and the dangerous buttons stay off until you allow each of them.

## How is this possible?

Mostly by standing on other people's work:

- [gpui](https://github.com/zed-industries/gpui) puts the pixels on the screen.
- tree-sitter colors the code at once, and Roslyn, which really understands C#, corrects it a moment later.
- MSBuild builds and NuGet fetches.
- netcoredbg does the stopping of time.

The windows, the editor, the docking, the profiler's charts and every single icon were made from scratch for this.

There is one rule above the others: the editor never waits. Whatever the rest is busy with, the letter you typed is on the screen.

## Is it finished?

No. Whatever does not work yet is drawn in red, so you won't have to find out by clicking.

## I want to help

Then read [CONTRIBUTING.md](docs/CONTRIBUTING.md). If you are an AI agent, read [AGENTS.md](AGENTS.md), and do what it says.

## License

`MIT OR Apache-2.0`, whichever you like better. See [LICENSE.md](LICENSE.md).

Rustide is an independent project and has nothing to do with the maker of any other software. Trademarks belong to their owners.
