using System.Text.Json;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>Tests for <see cref="KeptFiles"/>: TESTEXP-100 of specs/test/test-explorer.md.</summary>
public sealed class KeptFilesTests
{
    /// <summary>TESTEXP-100: whoever finds the folder after the process was ended can put back each file.</summary>
    [Fact]
    public void Keep_WhenAssembliesAreBuilt_ShouldListEachWithACopyOfIt()
    {
        // Arrange
        using CollectedBuild build = new();

        // Act
        KeptFiles.Keep(build.BuiltFolder, ["Shop.Core", "Not.Built"], build.KeptFolder);

        // Assert
        using JsonDocument list = JsonDocument.Parse(File.ReadAllText(Path.Combine(build.KeptFolder, KeptFiles.ListName)));
        JsonElement[] files = [.. list.RootElement.GetProperty("files").EnumerateArray()];
        Assert.Equal([build.AssemblyPath, Path.ChangeExtension(build.AssemblyPath, ".pdb")], files.Select(file => file.GetProperty("path").GetString()));
        string copy = Path.Combine(build.KeptFolder, files[0].GetProperty("copy").GetString() ?? "");
        Assert.Equal(CollectedBuild.Original, File.ReadAllText(copy));
    }

    /// <summary>TESTEXP-100: a file has its content and its time again, so that the next build finds nothing to do.</summary>
    [Fact]
    public void PutBack_WhenAnAssemblyWasChanged_ShouldRestoreItsContentAndTimeAndDeleteTheCopies()
    {
        // Arrange
        using CollectedBuild build = new();
        DateTime written = File.GetLastWriteTimeUtc(build.AssemblyPath);
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();

        // Act
        string? failure = kept.PutBack();

        // Assert
        Assert.Null(failure);
        Assert.Equal(CollectedBuild.Original, File.ReadAllText(build.AssemblyPath));
        Assert.Equal(written, File.GetLastWriteTimeUtc(build.AssemblyPath));
        Assert.False(Directory.Exists(build.KeptFolder));
    }

    /// <summary>TESTEXP-100: a file that is still in use can be put back later, because the copies stay.</summary>
    [Fact]
    public void PutBack_WhenTheCopyIsGone_ShouldSaySoAndKeepTheList()
    {
        // Arrange
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        File.Delete(Path.Combine(build.KeptFolder, "0.dll"));

        // Act
        string? failure = kept.PutBack();

        // Assert
        Assert.NotNull(failure);
        Assert.True(File.Exists(Path.Combine(build.KeptFolder, KeptFiles.ListName)));
    }
}
