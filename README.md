<p align="center">
  <img src="docs/images/icon.png" alt="The icon of Rustide: a purple letter R made from half a gear" width="128">
</p>

<h1 align="center">Rustide</h1>

<p align="center">
  <a href="https://github.com/BinaryAlley/rustide/releases"><img src="https://img.shields.io/github/v/release/BinaryAlley/rustide?include_prereleases&amp;label=release&amp;color=7c4dda" alt="Latest release"></a>
  <a href="LICENSE.md"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-7c4dda" alt="License: MIT or Apache-2.0"></a>
  <a href="#how-do-i-run-it"><img src="https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux-7c4dda" alt="Runs on Windows and Linux"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/written%20in-Rust-7c4dda" alt="Written in Rust"></a>
  <a href="https://github.com/BinaryAlley/rustide/releases"><img src="https://img.shields.io/github/downloads/BinaryAlley/rustide/total?label=downloads&amp;color=7c4dda" alt="Downloads"></a>
  <a href="https://github.com/BinaryAlley/rustide/commits/master"><img src="https://img.shields.io/github/last-commit/BinaryAlley/rustide?label=last%20commit&amp;color=7c4dda" alt="Last commit"></a>
</p>

For as long as there have been programmers, they have written code in one window, compiled it in a second one, and hunted for bugs with print statements in a third.

What if one program did all of it?

I know how that sounds. But I built it. I call it an "integrated development environment". It is for .NET, it is written in Rust, and it runs on Linux, Mac and Windows.

![Rustide with a solution of 77 projects open](docs/images/overview.png)

That is [Nemera](https://github.com/BinaryAlley/Nemera), a solution with 77 projects. Yes, all in one window. Yes, you can scroll, and not at 5 FPS :-)

Below are some things it can do. The screenshots are real. I had to take them, because nobody believed me.

## You can look inside a method without going there

Say you are reading code and it calls something you don't know. Until today you had to go and find that file, read it, and then remember where you came from.

Now you press a key and the other file opens *between two lines of the one you are reading*. And if that code calls something you don't know either, you do it again, right there. The two small dots at the top are the way back. Insane, i know! It blew my mind too, the first time!...

![A definition opened from inside another definition, between two lines of a third file](docs/images/peek-definition.png)

I have not found out how deep it goes. I stopped when I forgot what I was looking for XD

## You can see two files at the same time

I was told that one file is enough for anybody. Here are several, in groups, and one of them is split so that you see its top and its bottom at once. If you own a second monitor, you can drag a file onto it.

![Files in groups, one of them split](docs/images/document-groups.png)

## It knows who calls you

Above every method there is a small number. That is how many places use it. Click it and you get the places.

![The list of places that use a method, each with its line of code](docs/images/references.png)

People used to delete a method and wait to see who complained.

## You can stop time

Click beside a line, and the program freezes when it gets there. Every variable is lying around for you to look at, next to the list of who called whom to get there. Then you let it take one step, and look again.

![A program stopped at a line, with its variables, its call stack and its memory use](docs/images/debugging.png)

You can still use print statements if you miss them.

## You can watch your memory fill up

The runtime sorts your objects by how long they have survived. It calls the groups generations. Here they are, live, while the program runs, youngsters and pos and grandmas and all:

![The heap by generation while a program runs](docs/images/memory-timeline.png)

Take a snapshot, and every object in there is counted, weighed and sorted. This program has 790,669 of them. It stood still for 173 milliseconds while they were counted.

![What stands out in a snapshot: the largest types and the largest holders](docs/images/memory-overview.png)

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

It also remembers everything else you ever did, and draws it. Each line is a branch. You can watch them split up, run side by side for a while and find each other again. Click a commit and it tells you what you were thinking that day, and which files paid for it. (I won't tell you how hard it was to draw all those lines in Paint...)

![Branches splitting and merging, with one commit opened](docs/images/history.png)

## Other things that turned out to be possible

- It finishes your words for you, and is usually right about which one you meant.
- It underlines mistakes while you make them.
- Rename something in one place, and it is renamed everywhere.
- It installs NuGet packages.
- It lists your Docker containers and images, starts and stops them, and reads you their logs.
- Close it in the evening, open it in the morning, and everything is where you left it, down to the folders you had open.
- An AI agent can use it too, over MCP, with the same buttons that you have. That is off until you switch it on, and the dangerous buttons stay off until you allow each of them.

## How do I run it?

You download it, you unpack it, you start it. I made it ready for you: it is on the [releases page](https://github.com/BinaryAlley/rustide/releases).

Your computer also needs the [.NET 11 SDK](https://dotnet.microsoft.com/download). Rustide uses it to understand your code.

### On Windows

Take `rustide-windows-x64-release.zip`, unpack it, and start `rustide.exe` in the folder `rustide`. Windows may warn you that it has never heard of this program. Of course it hasn't. Nobody had one before.

### On Linux

Take `rustide-linux-x64-release.tar.gz`, and then:

```sh
tar -xzf rustide-linux-x64-release.tar.gz
./rustide/rustide
```

It needs a distribution from 2022 or newer, and it puts itself into your application menu.

### On a Mac

The code is there, but there is nothing to download yet: I have no Mac to try it on. If you have one, you could be the first person ever to run it.

## I would rather build it myself

I understand. I wouldn't trust me either. It is not as bad as it sounds.

### For Windows

You need [Git](https://git-scm.com) and the [C++ build tools that Rust asks for](https://rust-lang.github.io/rustup/installation/windows-msvc.html). Everything else, Rust and .NET included, is downloaded into the folder `tools` of this repository and nowhere else. If you change your mind, delete the folder and it was never there.

Open PowerShell in the repository and type:

```powershell
Set-ExecutionPolicy -Scope Process RemoteSigned    # Windows refuses scripts otherwise; only for this window
.\build\install-tools.ps1                          # downloads the tools, once
.\build\export-icons.ps1                           # turns the drawings into icons, once
.\build\build-rustide.ps1 -Configuration Release
.\bin\windows-x64\release\rustide.exe
```

The first time takes a while. After that it is a lot quicker.

### For Linux, with Docker

It works in Docker too. The version for Linux is built, tested and started inside a container, and your computer gets nothing installed but Docker itself. After the first three lines from above, with Docker running:

```powershell
.\build\build-linux.ps1 -Configuration Release
```

What comes out is `bin/linux-x64/rustide-linux-x64-release.tar.gz`, the same kind of file as on the releases page. The details are in [Linux builds](docs/technical/linux-builds.md).

For now this has to start on Windows, because the program that draws the icons is only set up there.

## How is this possible?

Mostly by standing on other people's work:

- [gpui](https://github.com/zed-industries/gpui) puts the pixels on the screen.
- tree-sitter colors the code at once, and Roslyn, which really understands C#, corrects it a moment later.
- MSBuild builds and NuGet fetches.
- netcoredbg does the stopping of time.

The windows, the editor, the docking, the profiler's charts and every single icon were made from scratch for this.

There is one rule above the others: the editor is never late. It arrives precisely when it means to. Whatever the rest is busy with, the letter you typed is on the screen.

## Is it finished?

No. Whatever does not work yet is drawn in red, so you won't have to find out by clicking.

## I want to help

Then read [CONTRIBUTING.md](docs/CONTRIBUTING.md). If you are an AI agent, read [AGENTS.md](AGENTS.md), and do what it says.

## License

`MIT OR Apache-2.0`, whichever you like better. See [LICENSE.md](LICENSE.md).

Rustide is an independent project and has nothing to do with the maker of any other software. Trademarks belong to their owners.
