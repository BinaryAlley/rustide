using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ReadDumpRequest"/> ended. Written as an object whose <c>kind</c> names the case. None of them holds a text of the program.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Read), "read")]
[JsonDerivedType(typeof(Refused), "refused")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
internal abstract record ReadDumpOutcome
{
    private ReadDumpOutcome()
    {
    }

    /// <summary>The three files are complete.</summary>
    /// <param name="AddressLength">How many bytes an address has in the program: 4 or 8.</param>
    /// <param name="ObjectCount">How many objects there are.</param>
    /// <param name="ReferenceCount">How many references they have.</param>
    /// <param name="HeapLength">How many bytes the file for the heap has.</param>
    /// <param name="ContentsLength">How many bytes the file for the bytes of the objects has.</param>
    /// <param name="LayoutsLength">How many bytes the file for the fields of the types has.</param>
    /// <param name="MissingByteCount">How many bytes of objects the dump does not have. They are zeros in the file.</param>
    public sealed record Read(
        uint AddressLength,
        ulong ObjectCount,
        ulong ReferenceCount,
        ulong HeapLength,
        ulong ContentsLength,
        ulong LayoutsLength,
        ulong MissingByteCount) : ReadDumpOutcome;

    /// <summary>The dump cannot be read. The three files are of no use, and need not exist.</summary>
    /// <param name="Reason">Why.</param>
    public sealed record Refused(DumpRefusal Reason) : ReadDumpOutcome;

    /// <summary>The frontend cancelled the request before everything was read.</summary>
    public sealed record Cancelled : ReadDumpOutcome;
}
