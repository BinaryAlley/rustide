namespace Rustide.Host.Protocol;

/// <summary>
/// Asks a host that was started with the argument <c>dump</c> to read the dump of a .NET program (MEMPROF-113). The host writes what is on the heap into three
/// new files, tells now and then how far it is with a <see cref="DumpReadProgressNotification"/>, and answers with one <see cref="ReadDumpResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="DumpPath">The absolute path of the dump.</param>
/// <param name="HeapPath">The absolute path of the file for the types, objects, references and roots. It must not exist.</param>
/// <param name="ContentsPath">The absolute path of the file for the bytes of the objects. It must not exist.</param>
/// <param name="LayoutsPath">The absolute path of the file for the fields of the types. It must not exist.</param>
/// <param name="MinimumFreeBytes">How many bytes have to stay free on the drive of these files.</param>
internal sealed record ReadDumpRequest(ulong RequestId, string DumpPath, string HeapPath, string ContentsPath, string LayoutsPath, ulong MinimumFreeBytes) : IMessageToHost
{
    /// <summary>The most characters of a path.</summary>
    public const int MaximumPathLength = 32_768;

    /// <summary>Checks what the JSON reader does not know.</summary>
    /// <exception cref="InvalidMessageException">Thrown when a path is too long.</exception>
    public void Check()
    {
        FieldCheck.CheckLength("dumpPath", DumpPath, MaximumPathLength);
        FieldCheck.CheckLength("heapPath", HeapPath, MaximumPathLength);
        FieldCheck.CheckLength("contentsPath", ContentsPath, MaximumPathLength);
        FieldCheck.CheckLength("layoutsPath", LayoutsPath, MaximumPathLength);
    }
}
