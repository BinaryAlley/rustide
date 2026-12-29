using System.Diagnostics;
using Microsoft.Diagnostics.Runtime;
using Rustide.Host.Protocol;

namespace Rustide.Host.Dumps;

/// <summary>Goes through the heap of a program once and tells everything on it: stretches, objects with their references and bytes, types, roots and static fields.</summary>
/// <param name="runtime">The runtime of the program.</param>
/// <param name="records">Takes everything but the bytes and the fields.</param>
/// <param name="contents">Takes the bytes of the objects.</param>
/// <param name="layouts">Takes the fields of the types.</param>
/// <param name="cancellation">Ends the work.</param>
internal sealed class HeapTelling(ClrRuntime runtime, HeapRecords records, ObjectContents contents, TypeLayouts layouts, CancellationToken cancellation)
{
    private const byte Large = 3;
    private const byte Pinned = 4;
    private const byte Frozen = 5;
    private const ulong ObjectsBetweenLooks = 4_096;

    // The frontend takes a silence of a minute for a reader that hangs, and has no use for more than a few numbers in a second.
    private static readonly TimeSpan ProgressInterval = TimeSpan.FromMilliseconds(250);

    private readonly Dictionary<ulong, ClrType> _types = [];
    private readonly HashSet<ulong> _staticObjects = [];
    private readonly List<ulong> _targets = [];
    private long _lastProgress = Stopwatch.GetTimestamp();

    /// <summary>Is told now and then how many objects were read.</summary>
    public required Action<ulong> Progress { get; init; }

    /// <summary>Tells everything.</summary>
    /// <exception cref="DumpRefusedException">Thrown when the dump has no heap, or too much of something.</exception>
    public void TellEverything()
    {
        ulong stretchLength = 0;
        ulong end = 0;
        foreach (ClrSegment segment in runtime.Heap.Segments.OrderBy(segment => segment.ObjectRange.Start))
        {
            MemoryRange range = segment.ObjectRange;
            if (range.End <= range.Start)
            {
                continue;
            }
            if (range.Start < end)
            {
                // Two stretches at the same place contradict each other.
                throw new DumpRefusedException(new DumpRefusal.Unreadable());
            }
            end = range.End;
            stretchLength += range.Length;
            TellStretches(segment);
            TellObjects(segment);
        }
        if (stretchLength == 0 || records.ObjectCount == 0)
        {
            // A dump of the smallest kinds knows where the heap was, but has nothing of it.
            throw new DumpRefusedException(new DumpRefusal.NoHeap());
        }
        TellStaticFields();
        TellHandles();
        TellRoots();
    }

    private void TellStretches(ClrSegment segment)
    {
        if (segment.Kind == GCSegmentKind.Ephemeral)
        {
            TellStretch(0, segment.Generation0);
            TellStretch(1, segment.Generation1);
            TellStretch(2, segment.Generation2);
            return;
        }
        byte part = segment.Kind switch
        {
            GCSegmentKind.Generation0 => 0,
            GCSegmentKind.Generation1 => 1,
            GCSegmentKind.Generation2 => 2,
            GCSegmentKind.Large => Large,
            GCSegmentKind.Pinned => Pinned,
            _ => Frozen,
        };
        TellStretch(part, segment.ObjectRange);
    }

    private void TellStretch(byte part, MemoryRange range)
    {
        if (range.End > range.Start)
        {
            records.AddStretch(part, range.Start, range.Length);
        }
    }

    private void TellObjects(ClrSegment segment)
    {
        ulong end = segment.ObjectRange.End;
        ulong next = segment.ObjectRange.Start;
        foreach (ClrObject found in segment.EnumerateObjects(carefully: true))
        {
            Look();
            ulong address = found.Address;
            if (address < next || address >= end)
            {
                throw new DumpRefusedException(new DumpRefusal.Unreadable());
            }
            if (found.IsFree || found.Type is not { } type)
            {
                next = address + 1;
                continue;
            }
            ulong size = found.Size;
            if (size == 0 || size > end - address)
            {
                // An object that says it is larger than its stretch, such as an array with an invented count, ends what can be known of the stretch.
                return;
            }
            next = address + size;
            Know(type);
            _targets.Clear();
            _targets.AddRange(found.EnumerateReferenceAddresses(carefully: true, considerDependantHandles: false).Where(target => target != 0));
            records.AddObject(address, size, type.MethodTable, _targets.Count);
            _targets.ForEach(records.AddReference);
            contents.Copy(address, size, cancellation);
        }
    }

    /// <summary>Tells a type when it is seen for the first time.</summary>
    private void Know(ClrType type)
    {
        if (!_types.TryAdd(type.MethodTable, type))
        {
            return;
        }
        TypeTraits traits = TypeTraits.None;
        traits |= type.IsArray ? TypeTraits.Array : TypeTraits.None;
        traits |= type.IsFinalizable ? TypeTraits.Finalizer : TypeTraits.None;
        traits |= type.BaseType?.Name == "System.MulticastDelegate" ? TypeTraits.Delegate : TypeTraits.None;
        records.AddType(type.MethodTable, type.Module?.Address ?? 0, RuntimeTypeName.From(type.Name ?? string.Empty), traits);
        layouts.Add(type);
    }

    private void TellStaticFields()
    {
        // Types with arguments are only found by their objects, and types without objects only by their modules.
        Dictionary<ulong, ClrType> types = new(_types);
        foreach (ClrModule module in runtime.EnumerateModules())
        {
            foreach ((ulong number, _) in module.EnumerateTypeDefToMethodTableMap())
            {
                cancellation.ThrowIfCancellationRequested();
                if (!types.ContainsKey(number) && runtime.Heap.GetTypeByMethodTable(number) is { } type)
                {
                    types.Add(number, type);
                }
            }
        }
        foreach (ClrType type in types.Values)
        {
            cancellation.ThrowIfCancellationRequested();
            foreach (ClrStaticField field in type.StaticFields.Where(field => field.IsObjectReference))
            {
                foreach (ClrAppDomain domain in runtime.AppDomains)
                {
                    TellStaticField(type, field.Name, () => field.ReadObject(domain), isOfThread: false);
                }
            }
            foreach (ClrThreadStaticField field in type.ThreadStaticFields.Where(field => field.IsObjectReference))
            {
                foreach (ClrThread thread in runtime.Threads.Where(thread => thread.IsAlive))
                {
                    TellStaticField(type, field.Name, () => field.ReadObject(thread), isOfThread: true);
                }
            }
        }
    }

    private void TellStaticField(ClrType type, string? name, Func<ClrObject> read, bool isOfThread)
    {
        ulong target;
        try
        {
            target = read().Address;
        }
        catch (Exception exception) when (exception is InvalidOperationException or ArgumentException or ArithmeticException or IOException)
        {
            // Such as a field of a type that the program has never used. Its object, if there is one, is still told as another root.
            return;
        }
        if (target == 0)
        {
            return;
        }
        Know(type);
        _staticObjects.Add(target);
        records.AddStaticField(target, type.MethodTable, TypeLayouts.ShownName(name ?? string.Empty), isOfThread);
    }

    private void TellHandles()
    {
        foreach (ClrHandle handle in runtime.EnumerateHandles())
        {
            cancellation.ThrowIfCancellationRequested();
            if (handle.HandleKind == ClrHandleKind.Dependent && handle.Object.Address != 0 && handle.Dependent.Address != 0)
            {
                records.AddWeakPair(handle.Object.Address, handle.Dependent.Address);
            }
        }
    }

    private void TellRoots()
    {
        foreach (ClrRoot root in runtime.Heap.EnumerateRoots())
        {
            Look();
            ulong target = root.Object.Address;
            bool isField = root.RootKind is ClrRootKind.StaticVar or ClrRootKind.ThreadStaticVar;
            if (target == 0 || (isField && _staticObjects.Contains(target)))
            {
                continue;
            }
            byte kind = root.RootKind switch
            {
                ClrRootKind.Stack => HeapRecords.LocalVariable,
                ClrRootKind.FinalizerQueue => HeapRecords.Finalizer,
                ClrRootKind.StrongHandle or ClrRootKind.PinnedHandle or ClrRootKind.AsyncPinnedHandle => HeapRecords.Handle,
                ClrRootKind.RefCountedHandle or ClrRootKind.SizedRefHandle => HeapRecords.Handle,
                _ => HeapRecords.OtherRoot,
            };
            RootTraits traits = root.IsPinned ? RootTraits.Pinning : RootTraits.None;
            traits |= root.RootKind == ClrRootKind.RefCountedHandle ? RootTraits.Counted : RootTraits.None;
            records.AddRoot(target, kind, traits);
        }
    }

    private void Look()
    {
        cancellation.ThrowIfCancellationRequested();
        if (records.ObjectCount % ObjectsBetweenLooks == 0 && Stopwatch.GetElapsedTime(_lastProgress) >= ProgressInterval)
        {
            _lastProgress = Stopwatch.GetTimestamp();
            Progress(records.ObjectCount);
        }
    }
}
