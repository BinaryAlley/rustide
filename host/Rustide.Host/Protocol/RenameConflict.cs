namespace Rustide.Host.Protocol;

/// <summary>A place in the texts before a rename that the new name brings into conflict (RENAME-016), in UTF-16 code units.</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="Start">Where the place starts.</param>
/// <param name="End">Where the place ends.</param>
internal sealed record RenameConflict(string Path, uint Start, uint End);
