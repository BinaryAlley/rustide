using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// Copies the bytes of objects into a file, one object after the other. An object begins with the address of its type, and the size of an object counts the bytes
/// before it that belong to the runtime. Neither is copied, so each object has its size without two addresses.
/// </summary>
/// <param name="file">The file.</param>
/// <param name="memory">The memory of the program.</param>
/// <param name="dumpLength">How many bytes the dump has.</param>
internal sealed class ObjectContents(NewFile file, IMemoryReader memory, ulong dumpLength)
{
    private const int PageLength = 4096;

    // A dump has every object that it can tell of, so all objects cannot have many more bytes than the dump. Pages that the system did not give are allowed for.
    private readonly ulong _maximumLength = (dumpLength * 2) + (64 * 1024 * 1024);
    private readonly byte[] _buffer = new byte[256 * 1024];

    /// <summary>How many bytes the dump does not have. They are zeros in the file.</summary>
    public ulong MissingByteCount { get; private set; }

    /// <summary>Returns how many bytes are copied of an object with <paramref name="size"/> bytes.</summary>
    /// <param name="size">The size of the object.</param>
    /// <param name="addressLength">How many bytes an address has.</param>
    /// <returns>The count.</returns>
    public static ulong LengthOf(ulong size, int addressLength)
    {
        ulong before = 2 * (ulong)addressLength;
        return size > before ? size - before : 0;
    }

    /// <summary>Copies the bytes of an object.</summary>
    /// <param name="address">The address of the object.</param>
    /// <param name="size">Its size.</param>
    /// <param name="cancellation">Ends the work.</param>
    /// <exception cref="DumpRefusedException">Thrown when the objects have more bytes than the dump can have, or they cannot be written.</exception>
    public void Copy(ulong address, ulong size, CancellationToken cancellation)
    {
        ulong rest = LengthOf(size, memory.PointerSize);
        if (rest > _maximumLength - Math.Min(file.Length, _maximumLength))
        {
            throw new DumpRefusedException(new DumpRefusal.TooLarge(DumpLimit.Contents));
        }
        ulong place = address + (ulong)memory.PointerSize;
        while (rest > 0)
        {
            cancellation.ThrowIfCancellationRequested();
            Span<byte> wanted = _buffer.AsSpan(0, (int)Math.Min(rest, (ulong)_buffer.Length));
            int count = Math.Clamp(memory.Read(place, wanted), 0, wanted.Length);
            if (count == 0)
            {
                // The rest of this page is missing, and the next one can be there.
                count = (int)Math.Min((ulong)wanted.Length, PageLength - (place % PageLength));
                wanted[..count].Clear();
                MissingByteCount += (ulong)count;
            }
            file.Write(wanted[..count]);
            place += (ulong)count;
            rest -= (ulong)count;
        }
    }
}
