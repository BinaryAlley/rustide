namespace Rustide.Host.Protocol;

/// <summary>The places in one file that a rename would change (RENAME-027). One of its version and its hash says which text is meant (RENAME-030).</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="Version">The version of the open document that the places are in, or <see langword="null"/> for a file that is not open.</param>
/// <param name="TextHash">
/// The SHA-256 of the text that the places are in, in UTF-8 and as lower-case hexadecimal, or <see langword="null"/> for an open document.
/// </param>
/// <param name="Places">The places, in order and not overlapping.</param>
internal sealed record FilePlaces(string Path, ulong? Version, string? TextHash, IReadOnlyList<RenamePlace> Places);
