using System.Collections.Immutable;
using System.Runtime.InteropServices;
using Microsoft.Diagnostics.Runtime;

namespace Rustide.Host.Dumps;

/// <summary>
/// Finds no file, so that nothing is ever loaded from the net for a dump (MEMPROF-114). ClrMD still reads the names of fields from the assemblies of the
/// program when they lie on a drive of this computer.
/// </summary>
internal sealed class NoFileLocator : IFileLocator
{
    /// <inheritdoc/>
    public string? FindPEImage(string fileName, int buildTimeStamp, int imageSize, bool checkProperties) => null;

    /// <inheritdoc/>
    public string? FindPEImage(string fileName, SymbolProperties archivedUnder, ImmutableArray<byte> buildIdOrUUID, OSPlatform originalPlatform, bool checkProperties) => null;
}
