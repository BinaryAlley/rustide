using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for <see cref="KeptFiles"/> when the folders are not as they were: COVERAGE-011 of specs/test/code-coverage.md and TESTEXP-100 of
/// specs/test/test-explorer.md.
/// </summary>
public sealed class KeptFilesLimitsTests
{
    /// <summary>COVERAGE-011: nothing behind a link in the folder of the originals is deleted with them.</summary>
    [Fact]
    public void PutBack_WhenALinkIsAmongTheOriginals_ShouldDeleteNothingBehindIt()
    {
        // Arrange
        using CollectedBuild build = new();
        string mine = Directory.CreateDirectory(Path.Combine(build.BuiltFolder, "mine")).FullName;
        string photo = Path.Combine(mine, "photo.txt");
        File.WriteAllText(photo, "my photo");
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        FolderLink.Make(Path.Combine(build.KeptFolder, "link"), mine);
        build.ChangeAssembly();

        // Act
        kept.PutBack();

        // Assert
        Assert.Equal("my photo", File.ReadAllText(photo));
        Assert.Equal(CollectedBuild.Original, File.ReadAllText(build.AssemblyPath));
    }

    /// <summary>COVERAGE-011: only the assemblies that were named are put back, so what a run has written beside them stays as it is.</summary>
    [Fact]
    public void PutBack_WhenOtherFilesHaveChanged_ShouldLeaveThem()
    {
        // Arrange
        using CollectedBuild build = new();
        string other = Path.Combine(build.BuiltFolder, "Other.dll");
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        File.WriteAllText(other, "written by a test");

        // Act
        string? failure = kept.PutBack();

        // Assert
        Assert.Null(failure);
        Assert.Equal("written by a test", File.ReadAllText(other));
    }

    /// <summary>COVERAGE-011: an assembly in use is said to be left, and a later try puts it back.</summary>
    [Fact]
    public void PutBack_WhenTheAssemblyIsInUse_ShouldSaySoAndPutItBackLater()
    {
        // Arrange
        if (!OperatingSystem.IsWindows())
        {
            // Other systems let a file be replaced while somebody reads it.
            return;
        }
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();

        // Act
        string? failure;
        using (new FileStream(build.AssemblyPath, FileMode.Open, FileAccess.Read, FileShare.None))
        {
            failure = kept.PutBack();
        }
        bool isListKept = File.Exists(Path.Combine(build.KeptFolder, KeptFiles.ListName));
        string? later = kept.PutBack();

        // Assert
        Assert.NotNull(failure);
        Assert.True(isListKept);
        Assert.Null(later);
        Assert.Equal(CollectedBuild.Original, File.ReadAllText(build.AssemblyPath));
    }
}
