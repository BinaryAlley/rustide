using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Why a host cannot read a dump (MEMPROF-104, MEMPROF-114, MEMPROF-124).</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Unreadable), "unreadable")]
[JsonDerivedType(typeof(NoRuntime), "noRuntime")]
[JsonDerivedType(typeof(NoHeap), "noHeap")]
[JsonDerivedType(typeof(MissingRuntimePart), "missingRuntimePart")]
[JsonDerivedType(typeof(OtherComputer), "otherComputer")]
[JsonDerivedType(typeof(TooLarge), "tooLarge")]
[JsonDerivedType(typeof(TooLittleSpace), "tooLittleSpace")]
[JsonDerivedType(typeof(NotWritable), "notWritable")]
internal abstract record DumpRefusal
{
    private DumpRefusal()
    {
    }

    /// <summary>The file is no dump, cannot be opened, or contradicts itself.</summary>
    public sealed record Unreadable : DumpRefusal;

    /// <summary>The program had no .NET runtime, or one that was compiled into it ahead of time.</summary>
    public sealed record NoRuntime : DumpRefusal;

    /// <summary>The dump does not have the heap.</summary>
    public sealed record NoHeap : DumpRefusal;

    /// <summary>The part of the runtime that explains its memory is not installed on this computer.</summary>
    /// <param name="RuntimeVersion">The version of the runtime, such as <c>10.0.4</c>.</param>
    public sealed record MissingRuntimePart(string RuntimeVersion) : DumpRefusal;

    /// <summary>The dump is from a computer with another operating system or processor architecture.</summary>
    /// <param name="System">What it is from, such as <c>linux arm64</c>.</param>
    public sealed record OtherComputer(string System) : DumpRefusal;

    /// <summary>There is more in the dump than a snapshot can have.</summary>
    /// <param name="Limit">The limit that was passed.</param>
    public sealed record TooLarge(DumpLimit Limit) : DumpRefusal;

    /// <summary>The drive of the three files has too little space.</summary>
    public sealed record TooLittleSpace : DumpRefusal;

    /// <summary>One of the three files cannot be made or written.</summary>
    public sealed record NotWritable : DumpRefusal;
}
