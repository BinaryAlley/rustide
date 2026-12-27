namespace Rustide.Host.Protocol;

/// <summary>What a change of several files does to one of them (RENAME-029). One of its version and its hash says which text is meant (RENAME-030).</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="Version">The version of the open document that the edits are for, or <see langword="null"/> for a file that is not open.</param>
/// <param name="TextHash">
/// The SHA-256 of the text that the edits are for, in UTF-8 and as lower-case hexadecimal, or <see langword="null"/> for an open document.
/// </param>
/// <param name="Edits">The edits, in order and not overlapping.</param>
internal sealed record FileEdits(string Path, ulong? Version, string? TextHash, IReadOnlyList<DocumentChange> Edits);
