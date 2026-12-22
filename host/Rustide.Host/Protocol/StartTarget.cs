namespace Rustide.Host.Protocol;

/// <summary>How the program that a project builds is started, in the configuration and platform the project was evaluated for.</summary>
/// <param name="Command">The program to start: the built program itself, or the .NET host that runs it.</param>
/// <param name="Arguments">The arguments of the command in order, each a single argument.</param>
/// <param name="WorkingDirectory">The folder the program starts in.</param>
/// <param name="IsConsoleProgram">Whether the program wants a console window, and is not one with windows of its own.</param>
internal sealed record StartTarget(string Command, IReadOnlyList<string> Arguments, string WorkingDirectory, bool IsConsoleProgram);
