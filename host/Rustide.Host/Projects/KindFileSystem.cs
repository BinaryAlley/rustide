using Microsoft.TemplateEngine.Abstractions.PhysicalFileSystem;
using Rustide.Host.Evaluation;

namespace Rustide.Host.Projects;

/// <summary>
/// The disk as the template engine of the .NET SDK sees it. The engine reads what it wants, but it writes nothing except
/// its cache: a project that it makes goes to <see cref="Produced"/>, and what it would like to keep in the user's folders
/// is dropped or refused. Each call ends once the request is cancelled, since the engine does not look for that by itself.
/// </summary>
/// <param name="cacheFolder">The absolute path of the only folder that the engine may write to.</param>
/// <param name="isCacheHidden">Whether the engine is to see no cache, because it could not work with the one that is there.</param>
/// <param name="cancellationToken">Ends every use.</param>
internal sealed class KindFileSystem(string cacheFolder, bool isCacheHidden, CancellationToken cancellationToken) : IPhysicalFileSystem
{
    // Names types that the engine would load and run. Rustide registers none, so such a file is not from Rustide.
    private const string ComponentFileName = "settings.json";

    private readonly string _cacheFolder = Path.GetFullPath(cacheFolder);

    /// <summary>What receives everything that is written; <see langword="null"/> while no project is made.</summary>
    public ProducedFiles? Produced { get; set; }

    /// <inheritdoc/>
    public bool DirectoryExists(string directory)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return !IsHidden(directory) && Directory.Exists(directory);
    }

    /// <inheritdoc/>
    public bool FileExists(string file)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return !IsHidden(file) && File.Exists(file);
    }

    /// <inheritdoc/>
    public Stream CreateFile(string path)
    {
        cancellationToken.ThrowIfCancellationRequested();
        if (Produced is { } produced)
        {
            return produced.AddFile(path);
        }
        return IsInCache(path) ? new CacheFileStream(path, cancellationToken) : throw Refusal(path);
    }

    /// <inheritdoc/>
    public void CreateDirectory(string path)
    {
        cancellationToken.ThrowIfCancellationRequested();
        if (Produced is { } produced)
        {
            produced.AddFolder(path);
            return;
        }
        // The engine makes the user's folders before it reads from them. It reads as well without them.
        if (IsInCache(path))
        {
            CacheFileStream.TryMakeFolder(path);
        }
    }

    /// <inheritdoc/>
    public string GetCurrentDirectory() => Directory.GetCurrentDirectory();

    /// <inheritdoc/>
    public IEnumerable<string> EnumerateFileSystemEntries(string directoryName, string pattern, SearchOption searchOption)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return Directory.EnumerateFileSystemEntries(directoryName, pattern, searchOption);
    }

    /// <inheritdoc/>
    public IEnumerable<string> EnumerateDirectories(string path, string pattern, SearchOption searchOption)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return Directory.EnumerateDirectories(path, pattern, searchOption);
    }

    /// <inheritdoc/>
    public IEnumerable<string> EnumerateFiles(string path, string pattern, SearchOption searchOption)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return Directory.EnumerateFiles(path, pattern, searchOption);
    }

    /// <inheritdoc/>
    public string ReadAllText(string path)
    {
        using StreamReader reader = new(OpenRead(path));
        return reader.ReadToEnd();
    }

    /// <inheritdoc/>
    public byte[] ReadAllBytes(string path)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return File.ReadAllBytes(path);
    }

    /// <inheritdoc/>
    public Stream OpenRead(string path)
    {
        cancellationToken.ThrowIfCancellationRequested();
        // Another host may replace its cache, and `dotnet new` the user's settings, while this one reads them.
        return new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
    }

    /// <inheritdoc/>
    public FileAttributes GetFileAttributes(string file) => File.GetAttributes(file);

    /// <inheritdoc/>
    public DateTime GetLastWriteTimeUtc(string file) => File.GetLastWriteTimeUtc(file);

    /// <inheritdoc/>
    public string PathRelativeTo(string target, string relativeTo)
    {
        string relative = Path.GetRelativePath(relativeTo, target);
        return Path.IsPathRooted(relative) || relative.StartsWith("..", StringComparison.Ordinal) ? Path.GetFullPath(target) : relative;
    }

    /// <summary>Watches nothing: the host answers one request and ends.</summary>
    public IDisposable WatchFileChanges(string filePath, FileSystemEventHandler fileChanged) => new MemoryStream();

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void WriteAllText(string path, string value) => throw Refusal(path);

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void FileCopy(string sourcePath, string targetPath, bool overwrite) => throw Refusal(targetPath);

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void DirectoryDelete(string path, bool recursive) => throw Refusal(path);

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void FileDelete(string path) => throw Refusal(path);

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void SetFileAttributes(string file, FileAttributes attributes) => throw Refusal(file);

    /// <summary>Is refused, as all that would change what is there.</summary>
    public void SetLastWriteTimeUtc(string file, DateTime lastWriteTimeUtc) => throw Refusal(file);

    private static UnauthorizedAccessException Refusal(string path) => new($"The template engine may not change {path}.");

    private bool IsInCache(string path)
    {
        string full = Path.GetFullPath(path);
        return full.Equals(_cacheFolder, ProjectPath.Comparison) || full.StartsWith(_cacheFolder + Path.DirectorySeparatorChar, ProjectPath.Comparison);
    }

    private bool IsHidden(string path) => IsInCache(path) && (isCacheHidden || Path.GetFileName(path).Equals(ComponentFileName, StringComparison.OrdinalIgnoreCase));
}
