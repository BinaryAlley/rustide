using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>
/// Tests for <see cref="KeptFiles"/> when the folders are not as they were: COVERAGE-011 and COVERAGE-015 of specs/test/code-coverage.md and TESTEXP-100 of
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
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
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

    /// <summary>
    /// COVERAGE-011, COVERAGE-015: when somebody has built the project again while the tests ran, the new assembly and its symbols stay, and that is said.
    /// </summary>
    [Fact]
    public void PutBack_WhenTheAssemblyWasBuiltAgain_ShouldKeepTheNewOneAndNameIt()
    {
        // Arrange
        using CollectedBuild build = new();
        string symbols = Path.ChangeExtension(build.AssemblyPath, ".pdb");
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        byte[] builtAgain = SampleAssembly.Create("Shop.Core", "BuiltAgain");
        File.WriteAllBytes(build.AssemblyPath, builtAgain);
        File.WriteAllText(symbols, "its new symbols");

        // Act
        string? said = kept.PutBack();

        // Assert
        Assert.Equal(builtAgain, File.ReadAllBytes(build.AssemblyPath));
        Assert.Equal("its new symbols", File.ReadAllText(symbols));
        Assert.Contains("Shop.Core.dll", said ?? "", StringComparison.Ordinal);
    }

    /// <summary>COVERAGE-011, COVERAGE-015: the same at the end of a run, whose messages name the file that was left.</summary>
    [Fact]
    public void End_WhenTheAssemblyWasBuiltAgain_ShouldKeepTheNewOneAndNameItInTheMessages()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection collection = new([build.Collector()], build.Target(), 0);
        collection.Begin("<RunSettings />");
        byte[] builtAgain = SampleAssembly.Create("Shop.Core", "BuiltAgain");
        File.WriteAllBytes(build.AssemblyPath, builtAgain);

        // Act
        TestsCollectedNotification left = Assert.Single(collection.End(1));

        // Assert
        Assert.Equal(builtAgain, File.ReadAllBytes(build.AssemblyPath));
        Assert.Contains(left.Messages, message => message.Text.Contains("Shop.Core.dll", StringComparison.Ordinal));
    }

    /// <summary>COVERAGE-015: what was kept replaces a changed assembly only when it is a whole one without the mark and with the same name.</summary>
    [Theory]
    [InlineData("another assembly")]
    [InlineData("changed too")]
    [InlineData("only a part of an assembly")]
    [InlineData("a text")]
    [InlineData("nothing")]
    public void PutBack_WhenWhatWasKeptIsNotTheOriginal_ShouldLeaveTheAssemblyAndNameIt(string keptCase)
    {
        // Arrange
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        byte[] changed = File.ReadAllBytes(build.AssemblyPath);
        byte[] content = keptCase switch
        {
            "another assembly" => SampleAssembly.Create("Shop.Other", "Built"),
            "changed too" => SampleAssembly.CreateChanged("Shop.Core"),
            "only a part of an assembly" => CollectedBuild.Original[..200],
            "a text" => "my notes"u8.ToArray(),
            _ => [],
        };
        File.WriteAllBytes(Path.Combine(build.KeptFolder, "0.dll"), content);

        // Act
        string? said = kept.PutBack();

        // Assert
        Assert.Equal(changed, File.ReadAllBytes(build.AssemblyPath));
        Assert.Contains("Shop.Core.dll", said ?? "", StringComparison.Ordinal);
    }

    /// <summary>COVERAGE-015: what is in the place of the assembly and is another one, or never was one, stays as it is and is named.</summary>
    [Theory]
    [InlineData("a changed assembly with another name")]
    [InlineData("a text")]
    public void PutBack_WhenAnotherFileIsInThePlaceOfTheAssembly_ShouldLeaveItAndNameIt(string fileCase)
    {
        // Arrange
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        byte[] other = fileCase == "a text" ? "my notes"u8.ToArray() : SampleAssembly.CreateChanged("Shop.Other");
        File.WriteAllBytes(build.AssemblyPath, other);

        // Act
        string? said = kept.PutBack();

        // Assert
        Assert.Equal(other, File.ReadAllBytes(build.AssemblyPath));
        Assert.Contains("Shop.Core.dll", said ?? "", StringComparison.Ordinal);
    }

    /// <summary>COVERAGE-015: an assembly that a collector has written only in part, or emptied, is put back.</summary>
    [Theory]
    [InlineData(0)]
    [InlineData(2)]
    [InlineData(200)]
    public void PutBack_WhenTheAssemblyIsOnlyPartlyWritten_ShouldPutItBack(int length)
    {
        // Arrange
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        File.WriteAllBytes(build.AssemblyPath, SampleAssembly.CreateChanged("Shop.Core")[..length]);

        // Act
        string? said = kept.PutBack();

        // Assert
        Assert.Null(said);
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
    }

    /// <summary>COVERAGE-015: nothing is put back through a link that has come into the place of the assembly.</summary>
    [Fact]
    public void PutBack_WhenALinkIsInThePlaceOfTheAssembly_ShouldLeaveWhatIsBehindIt()
    {
        // Arrange
        if (OperatingSystem.IsWindows())
        {
            // Links to files need a right there that the user of the tests may not have.
            return;
        }
        using CollectedBuild build = new();
        KeptFiles kept = KeptFiles.Keep(build.BuiltFolder, ["Shop.Core"], build.KeptFolder);
        build.ChangeAssembly();
        string elsewhere = Path.Combine(Directory.CreateDirectory(Path.Combine(build.BuiltFolder, "mine")).FullName, "mine.dll");
        File.Move(build.AssemblyPath, elsewhere);
        File.CreateSymbolicLink(build.AssemblyPath, elsewhere);
        byte[] before = File.ReadAllBytes(elsewhere);

        // Act
        string? said = kept.PutBack();

        // Assert
        Assert.Equal(before, File.ReadAllBytes(elsewhere));
        Assert.NotNull(new FileInfo(build.AssemblyPath).LinkTarget);
        Assert.Contains("Shop.Core.dll", said ?? "", StringComparison.Ordinal);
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
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
    }
}
