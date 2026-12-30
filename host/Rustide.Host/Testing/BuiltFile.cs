using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace Rustide.Host.Testing;

/// <summary>What a built file is, as far as it matters for putting the original of an assembly back (COVERAGE-015).</summary>
internal enum BuiltFileKind
{
    /// <summary>A whole program or library.</summary>
    Whole,

    /// <summary>Nothing, or the beginning of a program or library of which the rest was never written.</summary>
    Partial,

    /// <summary>Something that never was a program or library.</summary>
    Other,
}

/// <summary>What the bytes of a built file say of themselves. The frontend judges by the same when it puts files back.</summary>
/// <param name="Kind">What the file is.</param>
/// <param name="AssemblyName">The name of the assembly in it, or <see langword="null"/> when it has none.</param>
/// <param name="IsChanged">Whether a collector has changed it.</param>
internal sealed record BuiltFile(BuiltFileKind Kind, string? AssemblyName, bool IsChanged)
{
    /// <summary>What every assembly has in it that the collector has changed: the beginning of the name of the type that counts.</summary>
    private static ReadOnlySpan<byte> MarkOfCollector => "Coverlet.Core.Instrumentation.Tracker"u8;

    /// <summary>Looks at the content of a built file.</summary>
    /// <param name="content">The bytes of the file.</param>
    /// <returns>What it is.</returns>
    public static BuiltFile Read(byte[] content)
    {
        bool isChanged = content.AsSpan().IndexOf(MarkOfCollector) >= 0;
        if (content.Length > 0 && !content.AsSpan().StartsWith("MZ"u8))
        {
            return new BuiltFile(BuiltFileKind.Other, null, isChanged);
        }
        try
        {
            using PEReader reader = new(new MemoryStream(content, writable: false));
            if (reader.PEHeaders.SectionHeaders.Any(section => (long)section.PointerToRawData + section.SizeOfRawData > content.Length))
            {
                return new BuiltFile(BuiltFileKind.Partial, null, isChanged);
            }
            return new BuiltFile(BuiltFileKind.Whole, NameOf(reader), isChanged);
        }
        catch (Exception exception) when (exception is BadImageFormatException or IOException or ArgumentException)
        {
            return new BuiltFile(BuiltFileKind.Partial, null, isChanged);
        }
    }

    private static string? NameOf(PEReader reader)
    {
        try
        {
            if (!reader.HasMetadata)
            {
                return null;
            }
            MetadataReader metadata = reader.GetMetadataReader();
            return metadata.IsAssembly ? metadata.GetString(metadata.GetAssemblyDefinition().Name) : null;
        }
        catch (BadImageFormatException)
        {
            return null;
        }
    }
}
