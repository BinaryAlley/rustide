using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// A file that did not exist before and that only the user can read, because it can hold every secret of a program. It is written from its beginning to its end,
/// and looks now and then whether its drive has enough space (MEMPROF-107).
/// </summary>
internal sealed class NewFile : IDisposable
{
    private const int BufferLength = 1024 * 1024;
    private const ulong CheckedLength = 64 * 1024 * 1024;

    private readonly FileStream _stream;
    private readonly string _folder;
    private readonly ulong _minimumFreeBytes;
    private ulong _uncheckedLength;

    /// <summary>Creates the file.</summary>
    /// <param name="path">Its absolute path.</param>
    /// <param name="minimumFreeBytes">How many bytes have to stay free on its drive.</param>
    /// <exception cref="DumpRefusedException">Thrown when there is such a file already, it cannot be made, or the drive has too little space.</exception>
    public NewFile(string path, ulong minimumFreeBytes)
    {
        if (!Path.IsPathFullyQualified(path) || Path.GetDirectoryName(path) is not { } folder)
        {
            throw new DumpRefusedException(new DumpRefusal.NotWritable());
        }
        (_folder, _minimumFreeBytes) = (folder, minimumFreeBytes);
        CheckSpace();
        FileStreamOptions options = new() { Mode = FileMode.CreateNew, Access = FileAccess.Write, Share = FileShare.Read, BufferSize = BufferLength };
        if (!OperatingSystem.IsWindows())
        {
            options.UnixCreateMode = UnixFileMode.UserRead | UnixFileMode.UserWrite;
        }
        _stream = Guarded(() => new FileStream(path, options));
    }

    /// <summary>How many bytes were written.</summary>
    public ulong Length { get; private set; }

    /// <summary>Writes <paramref name="bytes"/> at the end.</summary>
    /// <param name="bytes">The bytes.</param>
    /// <exception cref="DumpRefusedException">Thrown when that is not possible, or the drive has too little space.</exception>
    public void Write(ReadOnlySpan<byte> bytes)
    {
        try
        {
            _stream.Write(bytes);
        }
        catch (IOException)
        {
            throw new DumpRefusedException(new DumpRefusal.NotWritable());
        }
        Length += (ulong)bytes.Length;
        _uncheckedLength += (ulong)bytes.Length;
        if (_uncheckedLength >= CheckedLength)
        {
            _uncheckedLength = 0;
            CheckSpace();
        }
    }

    /// <summary>Writes what is not in the file yet, and closes it.</summary>
    /// <exception cref="DumpRefusedException">Thrown when that is not possible.</exception>
    public void Finish() => Guarded(() =>
    {
        _stream.Flush();
        _stream.Dispose();
        return true;
    });

    /// <inheritdoc/>
    public void Dispose()
    {
        try
        {
            _stream.Dispose();
        }
        catch (IOException)
        {
            // What was not written belongs to a file that nobody will read.
        }
    }

    private static T Guarded<T>(Func<T> action)
    {
        try
        {
            return action();
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
            throw new DumpRefusedException(new DumpRefusal.NotWritable());
        }
    }

    private void CheckSpace()
    {
        try
        {
            string drive = OperatingSystem.IsWindows() ? Path.GetPathRoot(_folder) ?? _folder : _folder;
            if ((ulong)new DriveInfo(drive).AvailableFreeSpace < _minimumFreeBytes)
            {
                throw new DumpRefusedException(new DumpRefusal.TooLittleSpace());
            }
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or ArgumentException)
        {
            // The system does not tell how much is free on every kind of drive, and then writing tells.
        }
    }
}
