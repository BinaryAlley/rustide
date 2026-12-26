using Rustide.Host.Projects;

namespace Rustide.Host.Tests.Projects;

/// <summary>Tests for <see cref="CacheFileStream"/>: a file of the cache is whole at every moment (NEWPROJ-081 in specs/shell/new-project.md).</summary>
public sealed class CacheFileStreamTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("rustide-cache-").FullName;

    private string CacheFile => Path.Combine(_folder, "cache.json");

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    [Fact]
    public void Dispose_WhenThereIsAnOldFile_ShouldReplaceItOnlyThen()
    {
        // Arrange
        File.WriteAllText(CacheFile, "old");
        CacheFileStream stream = new(CacheFile, CancellationToken.None);

        // Act
        stream.Write("new"u8);
        string before = File.ReadAllText(CacheFile);
        stream.Dispose();
        stream.Dispose();

        // Assert
        Assert.Equal(("old", "new"), (before, File.ReadAllText(CacheFile)));
        Assert.Single(Directory.GetFiles(_folder));
    }

    /// <summary>Covers NEWPROJ-086: what a cancelled listing knows is not all there is.</summary>
    [Fact]
    public void Dispose_WhenTheRequestWasCancelled_ShouldKeepTheOldFile()
    {
        // Arrange
        File.WriteAllText(CacheFile, "old");
        using CancellationTokenSource cancellation = new();
        CacheFileStream stream = new(CacheFile, cancellation.Token);
        stream.Write("a part"u8);

        // Act
        cancellation.Cancel();
        stream.Dispose();

        // Assert
        Assert.Equal("old", File.ReadAllText(CacheFile));
    }

    [Fact]
    public void Dispose_WhenTheFileCannotBeWritten_ShouldLeaveNothingBehind()
    {
        // Arrange: a folder stands where the file has to go.
        Directory.CreateDirectory(CacheFile);
        CacheFileStream stream = new(CacheFile, CancellationToken.None);
        stream.Write("new"u8);

        // Act
        stream.Dispose();

        // Assert
        Assert.Empty(Directory.GetFiles(_folder, "*", SearchOption.AllDirectories));
    }
}
