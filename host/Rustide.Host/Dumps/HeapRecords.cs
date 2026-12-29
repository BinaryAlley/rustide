using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>
/// Writes what is on a heap in the form in which the events of a runtime tell it, so that Rustide reads a dump with the same checks: each block has the number
/// of its event, its length, and the fields that the public description of the event has.
/// </summary>
/// <param name="file">The file.</param>
/// <param name="addressLength">How many bytes an address has: 4 or 8.</param>
internal sealed class HeapRecords(NewFile file, int addressLength)
{
    /// <summary>The most characters of a name (MEMPROF-124).</summary>
    public const int MaximumNameLength = 4_096;

    /// <summary>The kind of a root that is a local variable.</summary>
    public const byte LocalVariable = 0;

    /// <summary>The kind of a root that is in the queue of finalizers.</summary>
    public const byte Finalizer = 1;

    /// <summary>The kind of a root that is a handle.</summary>
    public const byte Handle = 2;

    /// <summary>The kind of any other root.</summary>
    public const byte OtherRoot = 3;

    private const ulong MaximumObjectCount = 1_000_000_000;
    private const ulong MaximumReferenceCount = 4_000_000_000;
    private const ulong MaximumTypeCount = 1_000_000;

    // A block may have 4 MB. The longest entry, with its name, has less than 20 KB.
    private const int FullLength = 1024 * 1024;

    private readonly Block _types = new(15, IsNumbered: false, GapLength: 2);
    private readonly Block _roots = new(16, IsNumbered: true, GapLength: 2);
    private readonly Block _pairs = new(17, IsNumbered: true, GapLength: 2);
    private readonly Block _objects = new(18, IsNumbered: true, GapLength: 2);
    private readonly Block _references = new(19, IsNumbered: true, GapLength: 2);
    private readonly Block _staticFields = new(38, IsNumbered: false, GapLength: 10);
    private ulong _typeCount;

    /// <summary>How many objects were added.</summary>
    public ulong ObjectCount { get; private set; }

    /// <summary>How many references were added.</summary>
    public ulong ReferenceCount { get; private set; }

    /// <summary>Adds a type.</summary>
    /// <param name="type">Its number.</param>
    /// <param name="module">The number of its module.</param>
    /// <param name="name">Its name in the runtime's way of writing.</param>
    /// <param name="traits">What it is.</param>
    public void AddType(ulong type, ulong module, string name, TypeTraits traits)
    {
        CheckLimit(++_typeCount, MaximumTypeCount, DumpLimit.Types);
        RecordBlock entries = Entry(_types);
        entries.AddLong(type);
        entries.AddLong(module);
        entries.AddNumber(0);
        entries.AddNumber((uint)traits);
        entries.AddByte(0);
        entries.AddText(Cut(name));
        entries.AddNumber(0);
    }

    /// <summary>Adds an object, whose references follow with <see cref="AddReference"/> before the next object.</summary>
    /// <param name="address">Its address.</param>
    /// <param name="size">Its own size.</param>
    /// <param name="type">The number of its type.</param>
    /// <param name="referenceCount">How many references it has.</param>
    public void AddObject(ulong address, ulong size, ulong type, int referenceCount)
    {
        CheckLimit(++ObjectCount, MaximumObjectCount, DumpLimit.Objects);
        RecordBlock entries = Entry(_objects);
        AddAddress(entries, address);
        entries.AddLong(size);
        entries.AddLong(type);
        entries.AddLong((ulong)referenceCount);
    }

    /// <summary>Adds a reference of the last object.</summary>
    /// <param name="target">The address where it leads.</param>
    public void AddReference(ulong target)
    {
        CheckLimit(++ReferenceCount, MaximumReferenceCount, DumpLimit.References);
        RecordBlock entries = Entry(_references);
        AddAddress(entries, target);
        entries.AddNumber(0);
    }

    /// <summary>Adds a root.</summary>
    /// <param name="target">The address of the object that it holds.</param>
    /// <param name="kind">Its kind, one of those above.</param>
    /// <param name="traits">What it does to the object.</param>
    public void AddRoot(ulong target, byte kind, RootTraits traits)
    {
        RecordBlock entries = Entry(_roots);
        AddAddress(entries, target);
        entries.AddByte(kind);
        entries.AddNumber((uint)traits);
        AddAddress(entries, 0);
    }

    /// <summary>Adds an entry of a weak table.</summary>
    /// <param name="key">The address of the key.</param>
    /// <param name="value">The address of the value, which the key holds.</param>
    public void AddWeakPair(ulong key, ulong value)
    {
        RecordBlock entries = Entry(_pairs);
        AddAddress(entries, key);
        AddAddress(entries, value);
        AddAddress(entries, 0);
    }

    /// <summary>Adds a static field that holds an object.</summary>
    /// <param name="target">The address of the object.</param>
    /// <param name="type">The number of the type that declares the field.</param>
    /// <param name="name">The name of the field.</param>
    /// <param name="isOfThread">Whether each thread has its own value.</param>
    public void AddStaticField(ulong target, ulong type, string name, bool isOfThread)
    {
        RecordBlock entries = Entry(_staticFields);
        entries.AddLong(0);
        entries.AddLong(target);
        entries.AddLong(type);
        entries.AddNumber(isOfThread ? 1u : 0u);
        entries.AddText(Cut(name));
    }

    /// <summary>Adds a stretch of the heap.</summary>
    /// <param name="part">The number of its part: a generation, 3 for large, 4 for pinned and 5 for frozen objects.</param>
    /// <param name="start">Where it starts.</param>
    /// <param name="length">How many bytes it has.</param>
    public void AddStretch(byte part, ulong start, ulong length)
    {
        RecordBlock stretch = new();
        stretch.AddByte(part);
        AddAddress(stretch, start);
        stretch.AddLong(length);
        stretch.AddLong(length);
        WriteRecord(23, stretch.Bytes);
    }

    /// <summary>Writes the blocks that are not full.</summary>
    public void Flush()
    {
        foreach (Block block in (Block[])[_types, _objects, _references, _roots, _pairs, _staticFields])
        {
            WriteBlock(block);
        }
    }

    private static string Cut(string name)
    {
        // Rustide counts characters and cuts for itself. This only keeps a block small.
        return name.Length > 2 * MaximumNameLength ? name[..(2 * MaximumNameLength)] : name;
    }

    private static void CheckLimit(ulong count, ulong maximum, DumpLimit limit)
    {
        if (count > maximum)
        {
            throw new DumpRefusedException(new DumpRefusal.TooLarge(limit));
        }
    }

    private RecordBlock Entry(Block block)
    {
        if (block.Entries.Length >= FullLength)
        {
            WriteBlock(block);
        }
        block.Entries.EntryCount++;
        return block.Entries;
    }

    private void AddAddress(RecordBlock entries, ulong address)
    {
        if (addressLength == sizeof(uint))
        {
            entries.AddNumber((uint)address);
        }
        else
        {
            entries.AddLong(address);
        }
    }

    private void WriteBlock(Block block)
    {
        if (block.Entries.EntryCount == 0)
        {
            return;
        }
        RecordBlock record = new();
        if (block.IsNumbered)
        {
            record.AddNumber(block.NextNumber++);
        }
        record.AddNumber(block.Entries.EntryCount);
        record.AddBytes(new byte[block.GapLength]);
        record.AddBytes(block.Entries.Bytes);
        WriteRecord(block.Kind, record.Bytes);
        block.Entries.Clear();
    }

    private void WriteRecord(byte kind, ReadOnlySpan<byte> payload)
    {
        RecordBlock header = new();
        header.AddByte(kind);
        header.AddNumber((uint)payload.Length);
        file.Write(header.Bytes);
        file.Write(payload);
    }

    /// <summary>The entries of one kind that are not written yet.</summary>
    /// <param name="Kind">The number of the event.</param>
    /// <param name="IsNumbered">Whether its blocks are numbered.</param>
    /// <param name="GapLength">How many bytes without a meaning here stand before the entries.</param>
    private sealed record Block(byte Kind, bool IsNumbered, int GapLength)
    {
        public RecordBlock Entries { get; } = new();

        public uint NextNumber { get; set; }
    }
}

/// <summary>What a type is, with the numbers of the event about types.</summary>
[Flags]
internal enum TypeTraits : uint
{
    /// <summary>Nothing special.</summary>
    None = 0,

    /// <summary>A type of delegates.</summary>
    Delegate = 1,

    /// <summary>Its objects have a finalizer.</summary>
    Finalizer = 2,

    /// <summary>A type of arrays.</summary>
    Array = 8,
}

/// <summary>What a root does to its object, with the numbers of the event about roots.</summary>
[Flags]
internal enum RootTraits : uint
{
    /// <summary>It only holds it.</summary>
    None = 0,

    /// <summary>It keeps it at its address.</summary>
    Pinning = 1,

    /// <summary>It holds it only while it is counted as used.</summary>
    Counted = 8,
}
