using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// The files and folders that the template engine makes for one kind. They exist in memory only: what is written to the
/// disk is decided afterwards (<see cref="CreationPlan"/>), when it is known what all of it is.
/// </summary>
internal sealed class ProducedFiles
{
    /// <summary>How many bytes the files can have together (NEWPROJ-088).</summary>
    public const long MaximumContentLength = 256L * 1024 * 1024;

    private readonly Dictionary<string, FileContent> _contents = new(ProjectPath.Comparer);
    private readonly List<string> _files = [];
    private readonly HashSet<string> _folders = new(ProjectPath.Comparer);
    private long _contentLength;

    /// <summary>The absolute paths of the files, without <c>.</c> and <c>..</c>, each once, in the order in which they were made.</summary>
    public IReadOnlyList<string> Files => _files;

    /// <summary>The absolute paths of the folders that were made for themselves. That a file needs its folder is not among them.</summary>
    public IReadOnlyCollection<string> Folders => _folders;

    /// <summary>Whether the engine was stopped because it made more files than a plan can hold, or more in them than <see cref="MaximumContentLength"/>.</summary>
    public bool AreTooMany { get; private set; }

    /// <summary>Returns the content of the file <paramref name="path"/>.</summary>
    /// <param name="path">A path of <see cref="Files"/>.</param>
    public byte[] ContentOf(string path) => _contents[path].ToArray();

    /// <summary>Returns whether <paramref name="path"/> is one of <see cref="Files"/>.</summary>
    public bool Contains(string path) => _contents.ContainsKey(path);

    /// <summary>Remembers the folder <paramref name="path"/>.</summary>
    public void AddFolder(string path) => _folders.Add(Path.TrimEndingDirectorySeparator(Path.GetFullPath(path)));

    /// <summary>Remembers the file <paramref name="path"/>, in the place of an earlier one with the same path.</summary>
    /// <returns>The stream for the content of the file.</returns>
    /// <exception cref="IOException">Thrown when there are too many files, or when the name means something else than a file.</exception>
    public Stream AddFile(string path)
    {
        string file = Path.GetFullPath(path);
        // In a file name of Windows a colon starts the name of a hidden second content, also in a file that exists.
        if (OperatingSystem.IsWindows() && file.LastIndexOf(':') > Path.GetPathRoot(file)?.Length - 1)
        {
            throw new IOException($"A file name cannot have a colon: {file}");
        }
        FileContent content = new(this);
        if (!_contents.TryAdd(file, content))
        {
            _contentLength -= _contents[file].Length;
            _contents[file] = content;
            return content;
        }
        if (_files.Count >= ProjectMessageLimits.PlannedPathCount)
        {
            AreTooMany = true;
            throw new IOException($"The kind makes more than {ProjectMessageLimits.PlannedPathCount} files.");
        }
        _files.Add(file);
        return content;
    }

    // Counts what a file is about to grow by, before there is memory for it.
    private void Grow(long length)
    {
        if (_contentLength + length > MaximumContentLength)
        {
            AreTooMany = true;
            throw new IOException($"The kind makes files with more than {MaximumContentLength} bytes together.");
        }
        _contentLength += length;
    }

    // The content of one file. Every other way of writing to a stream leads to one of these three.
    private sealed class FileContent(ProducedFiles files) : MemoryStream
    {
        public override void SetLength(long value)
        {
            files.Grow(value - Length);
            base.SetLength(value);
        }

        public override void Write(byte[] buffer, int offset, int count)
        {
            files.Grow(Math.Max(0, Position + count - Length));
            base.Write(buffer, offset, count);
        }

        public override void WriteByte(byte value)
        {
            files.Grow(Math.Max(0, Position + 1 - Length));
            base.WriteByte(value);
        }
    }
}
