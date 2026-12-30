using System.Text;
using Rustide.Host;
using Rustide.Host.Building;
using Rustide.Host.Dumps;
using Rustide.Host.Evaluation;
using Rustide.Host.Packages;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;

// The .NET runtime looks for SDKs in the places that a `global.json` of the current folder names, whichever folder is asked
// about, and what lies there would run in this process (NEWPROJ-115). So that folder is this program's own, whoever started it.
Environment.CurrentDirectory = AppContext.BaseDirectory;

// Standard output carries protocol lines and nothing else. Everything else that writes to the console, such as MSBuild
// or a library, goes to standard error instead.
Stream protocolOutput = Console.OpenStandardOutput();
Console.SetOut(Console.Error);

if (args is [SdkLocator.Argument, var folder])
{
    // Only this program starts itself this way, and it reads nothing but the answer.
    SdkLocator.Answer(folder, protocolOutput);
    return 0;
}

using StreamReader input = new(Console.OpenStandardInput(), new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), detectEncodingFromByteOrderMarks: false);
MessageWriter output = new(protocolOutput);
if (args is ["build"])
{
    // The text of MSBuild and of compilers goes to standard error, not to the protocol, so the diagnostics do too.
    await new BuildSession(input, output, TextWriter.Synchronized(Console.Error)).RunAsync();
    // A build that did not react to being ended may still have threads; they must not keep the process.
    Environment.Exit(0);
}
if (args is ["test"])
{
    // The test platform and the test frameworks write to standard error too, from their own threads.
    await new TestSession(input, output, TextWriter.Synchronized(Console.Error), StartedPrograms.Track).RunAsync();
    // A test platform that did not react to being ended may still have threads; they must not keep the process.
    Environment.Exit(0);
}
if (args is ["projects"])
{
    // The template engine of the .NET SDK logs from its own threads.
    await new ProjectSession(input, output, TextWriter.Synchronized(Console.Error)).RunAsync();
    // An engine that did not react to being cancelled may still have threads; they must not keep the process.
    Environment.Exit(0);
}
if (args is ["packages"])
{
    // NuGet waits for sources on threads of its own.
    await new PackagesSession(input, output, TextWriter.Synchronized(Console.Error)).RunAsync();
    // One that still waits for a source must not keep the process.
    Environment.Exit(0);
}
if (args is ["dump"])
{
    await new DumpSession(input, output, TextWriter.Synchronized(Console.Error)).RunAsync();
    // The part of the runtime that reads its memory is native code, whose threads must not keep the process.
    Environment.Exit(0);
}
await new HostSession(input, output, Console.Error).RunAsync();
return 0;
