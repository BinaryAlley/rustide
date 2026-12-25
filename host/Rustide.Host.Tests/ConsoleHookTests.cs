using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using Rustide.ConsoleHook;

namespace Rustide.Host.Tests;

/// <summary>
/// The startup hook that the .NET runtime loads into a debugged console program (DEBUGRUN-144). That it moves a program is tested with real programs in
/// apps/rustide-cli.
/// </summary>
public sealed class ConsoleHookTests
{
    private static readonly string HookPath = Path.Combine(AppContext.BaseDirectory, "Rustide.ConsoleHook.dll");

    /// <summary>Every build and every package takes the folder of the host, and Rustide looks for the hook there.</summary>
    [Fact]
    public void Build_WhenTheHostIsBuilt_PutsTheHookBesideIt()
    {
        string hostFolder = Path.GetDirectoryName(typeof(HostSession).Assembly.Location)!;

        Assert.True(File.Exists(Path.Combine(hostFolder, "Rustide.ConsoleHook.dll")));
    }

    /// <summary>It loads no library into the program that would not be there without it: every program needs System.Runtime.</summary>
    [Fact]
    public void References_OfTheHook_AreSystemRuntimeAlone()
    {
        using PEReader file = new(File.OpenRead(HookPath));
        MetadataReader metadata = file.GetMetadataReader();

        IEnumerable<(string, Version)> references = metadata.AssemblyReferences
            .Select(metadata.GetAssemblyReference)
            .Select(reference => (metadata.GetString(reference.Name), reference.Version));

        (string name, Version version) = Assert.Single(references);
        Assert.Equal("System.Runtime", name);
        // The one of .NET Core 3.0, the first version that runs startup hooks.
        Assert.True(version <= new Version(4, 2, 1, 0), $"the hook needs System.Runtime {version}");
    }

    [Theory]
    [InlineData(null, null)]
    [InlineData("ours.dll", null)]
    [InlineData("ours.dll;", null)]
    [InlineData("ours.dll;first.dll", "first.dll")]
    [InlineData("ours.dll;first.dll;second.dll", "first.dll;second.dll")]
    public void WithoutFirst_WhenThereAreHooks_KeepsThoseOfTheUser(string? hooks, string? expected)
    {
        Assert.Equal(expected, ConsoleInvitation.WithoutFirst(hooks));
    }

    [Theory]
    [InlineData("4711", 4711u)]
    [InlineData("4294967295", uint.MaxValue)]
    [InlineData("4294967296", null)]
    [InlineData("99999999999", null)]
    [InlineData("-1", null)]
    [InlineData(" 1", null)]
    [InlineData("", null)]
    [InlineData(null, null)]
    public void NumberOf_WhenGivenText_TakesOnlyDigitsOfAProcessNumber(string? text, uint? expected)
    {
        Assert.Equal(expected, ConsoleInvitation.NumberOf(text));
    }

    [Theory]
    [InlineData(5, "{\"type\":\"notMoved\",\"step\":\"joinConsole\",\"systemError\":5}")]
    [InlineData(1234, "{\"type\":\"notMoved\",\"step\":\"joinConsole\",\"systemError\":1234}")]
    [InlineData(0, "{\"type\":\"notMoved\",\"step\":\"joinConsole\",\"systemError\":null}")]
    public void NotMoved_WhenThereIsAnError_WritesTheMessageOfTheSpecification(int error, string expected)
    {
        Assert.Equal(expected, ConsoleMove.NotMoved("joinConsole", error));
    }
}
