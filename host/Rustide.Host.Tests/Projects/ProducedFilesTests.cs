using Rustide.Host.Projects;

namespace Rustide.Host.Tests.Projects;

/// <summary>Tests for <see cref="ProducedFiles"/>: how much a kind can make (NEWPROJ-088 in specs/shell/new-project.md).</summary>
public sealed class ProducedFilesTests
{
    private const int Half = (int)(ProducedFiles.MaximumContentLength / 2);

    private static readonly string Folder = Path.Combine(Path.GetTempPath(), "Gate");

    /// <summary>Covers NEWPROJ-088: all files count together, up to the last byte.</summary>
    [Fact]
    public void AddFile_WhenTheContentsReachTheLimitTogether_ShouldTakeNoMore()
    {
        // Arrange
        ProducedFiles files = new();
        using Stream first = files.AddFile(Path.Combine(Folder, "a.txt"));
        using Stream second = files.AddFile(Path.Combine(Folder, "b.txt"));
        first.SetLength(Half);
        second.SetLength(Half);
        bool wereTooMany = files.AreTooMany;

        // Act
        Exception? failure = Record.Exception(() => second.Seek(0, SeekOrigin.End) == Half ? Write(second) : null);

        // Assert
        Assert.False(wereTooMany);
        Assert.IsType<IOException>(failure);
        Assert.True(files.AreTooMany);
        Assert.Equal(Half, second.Length);

        static object? Write(Stream stream)
        {
            stream.WriteByte(1);
            return null;
        }
    }

    /// <summary>Covers NEWPROJ-088, for each way in which a stream can be written.</summary>
    [Fact]
    public async Task AddFile_WhenMoreIsWrittenInAnyWay_ShouldRefuseIt()
    {
        // Arrange
        CancellationToken cancellationToken = TestContext.Current.CancellationToken;
        byte[] two = [1, 2];
        Func<Stream, Task>[] ways =
        [
            stream => Task.Run(() => stream.Write(two, 0, 2), cancellationToken),
            stream => Task.Run(() => stream.Write(two.AsSpan()), cancellationToken),
            stream => stream.WriteAsync(two, 0, 2, cancellationToken),
            stream => stream.WriteAsync(two.AsMemory(), cancellationToken).AsTask(),
            stream => new MemoryStream(two).CopyToAsync(stream, cancellationToken),
            stream => Task.Run(() => stream.SetLength(stream.Length + 2), cancellationToken),
        ];

        foreach (Func<Stream, Task> write in ways)
        {
            ProducedFiles files = new();
            using Stream full = files.AddFile(Path.Combine(Folder, "a.txt"));
            full.SetLength(ProducedFiles.MaximumContentLength - 1);
            using Stream next = files.AddFile(Path.Combine(Folder, "b.txt"));

            // Act
            Exception? failure = await Record.ExceptionAsync(() => write(next));

            // Assert
            Assert.IsType<IOException>(failure);
            Assert.True(files.AreTooMany);
        }
    }

    /// <summary>Covers NEWPROJ-088: writing over what is there, and a file in the place of an earlier one, take nothing more.</summary>
    [Fact]
    public void AddFile_WhenAFileIsWrittenAgain_ShouldCountItOnce()
    {
        // Arrange
        ProducedFiles files = new();
        string path = Path.Combine(Folder, "a.txt");
        using Stream earlier = files.AddFile(path);
        earlier.SetLength(ProducedFiles.MaximumContentLength);
        earlier.Position = 0;
        earlier.Write([1, 2]);

        // Act
        using Stream later = files.AddFile(path);
        later.SetLength(ProducedFiles.MaximumContentLength);

        // Assert
        Assert.False(files.AreTooMany);
        Assert.Equal([path], files.Files);
    }
}
