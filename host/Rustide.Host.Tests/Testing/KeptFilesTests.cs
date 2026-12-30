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
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(copy));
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
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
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

    /// <summary>COVERAGE-015: the symbols are put back before their assembly, so that what is left after an interruption is still known by the assembly.</summary>
    [Fact]
    public void PutBack_WhenTheAssemblyCannotBePutBack_ShouldHavePutBackTheSymbols()
    {
        // Arrange
        using CollectedBuild build = new();
        string symbols = Path.ChangeExtension(build.AssemblyPath, ".pdb");
        string original = File.ReadAllText(symbols);
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        File.WriteAllText(symbols, original + " and more");
        File.Delete(Path.Combine(build.KeptFolder, "0.dll"));

        // Act
        string? failure = kept.PutBack();

        // Assert
        Assert.NotNull(failure);
        Assert.Equal(original, File.ReadAllText(symbols));
        Assert.NotEqual(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
    }

    /// <summary>COVERAGE-015: a built file that is a link is not given to a collector, since what is behind it is no output of this build.</summary>
    [Fact]
    public void Keep_WhenABuiltFileIsALink_ShouldRefuseIt()
    {
        // Arrange
        if (OperatingSystem.IsWindows())
        {
            // Links to files need a right there that the user of the tests may not have.
            return;
        }
        using CollectedBuild build = new();
        string elsewhere = Path.Combine(build.BuiltFolder, "elsewhere.txt");
        File.Move(build.AssemblyPath, elsewhere);
        File.CreateSymbolicLink(build.AssemblyPath, elsewhere);

        // Act
        IOException exception = Assert.Throws<IOException>(() => KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder));

        // Assert
        Assert.Contains(build.AssemblyPath, exception.Message, StringComparison.Ordinal);
        Assert.False(File.Exists(Path.Combine(build.KeptFolder, KeptFiles.ListName)));
    }
}
