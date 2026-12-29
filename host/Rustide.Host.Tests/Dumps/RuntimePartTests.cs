using Rustide.Host.Dumps;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Dumps;

/// <summary>Tests for <see cref="RuntimePart"/> (MEMPROF-114).</summary>
public sealed class RuntimePartTests
{
    /// <summary>Covers MEMPROF-114: the version that is missing is named as people know it.</summary>
    [Theory]
    [InlineData("8.0.724.31311", false, "8.0.7")]
    [InlineData("11.0.126.57004", false, "11.0.1")]
    [InlineData("10.0.4", false, "10.0.4")]
    [InlineData("4.8.9310.0", true, "4.8.9310.0")]
    public void NameOf_WhenVersionIsThatOfARuntime_ShouldReturnTheKnownName(string version, bool isFramework, string expected) =>
        Assert.Equal(expected, RuntimePart.NameOf(Version.Parse(version), isFramework));

    /// <summary>Covers MEMPROF-114: only installed runtimes with the same two first numbers are tried, the newest first.</summary>
    [Fact]
    public void VersionFolders_WhenRuntimesAreInstalled_ShouldReturnThoseThatCanFit()
    {
        // Arrange
        using DumpFolder root = new();
        foreach (string version in (string[])["8.0.9", "8.0.21", "8.1.3", "9.0.1", "8.0.0-rc.1", "80.0.1"])
        {
            Directory.CreateDirectory(root.PathOf($"shared/Microsoft.NETCore.App/{version}"));
        }

        // Act
        IReadOnlyList<string> folders = RuntimePart.VersionFolders(root.Path, new Version(8, 0, 724, 1));

        // Assert
        Assert.Equal(["8.0.21", "8.0.9", "8.0.0-rc.1"], folders.Select(Path.GetFileName));
    }

    /// <summary>Covers MEMPROF-114: a place without runtimes has none.</summary>
    [Fact]
    public void VersionFolders_WhenNothingIsInstalled_ShouldReturnNone()
    {
        // Arrange
        using DumpFolder root = new();

        // Act and assert
        Assert.Empty(RuntimePart.VersionFolders(root.Path, new Version(8, 0, 1)));
    }
}
