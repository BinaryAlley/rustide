namespace Rustide.Host.Projects;

/// <summary>
/// The new content of one file of the cache. It takes the place of the old one in a single step when the stream is closed,
/// so that another host that reads or writes the same cache at the same time sees one of the two, and never a half. What
/// cannot be written is left out without an error: a cache costs time when it is missing, and nothing else.
/// </summary>
/// <param name="path">The absolute path of the file.</param>
/// <param name="cancellationToken">Once it is cancelled the old file stays, since the new content may be a part of it only.</param>
internal sealed class CacheFileStream(string path, CancellationToken cancellationToken) : MemoryStream
{
    private bool _isClosed;

    /// <summary>Makes the folder <paramref name="folder"/> of the cache, if that is possible.</summary>
    public static void TryMakeFolder(string folder)
    {
        try
        {
            Directory.CreateDirectory(folder);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            // Then the engine works without a cache.
        }
    }

    /// <inheritdoc/>
    protected override void Dispose(bool disposing)
    {
        if (disposing && !_isClosed)
        {
            _isClosed = true;
            if (!cancellationToken.IsCancellationRequested)
            {
                TryWrite(ToArray());
            }
        }
        base.Dispose(disposing);
    }

    private void TryWrite(byte[] content)
    {
        string unfinished = $"{path}.{Guid.NewGuid():N}.new";
        try
        {
            File.WriteAllBytes(unfinished, content);
            File.Move(unfinished, path, overwrite: true);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            TryDelete(unfinished);
        }
    }

    private static void TryDelete(string file)
    {
        try
        {
            File.Delete(file);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            // The whole folder may be deleted at any time, and this file with it.
        }
    }
}
