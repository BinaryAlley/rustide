namespace Rustide.Host.Protocol;

/// <summary>A place where the name stands that a rename would change, with its <c>@</c> if it has one, in UTF-16 code units.</summary>
/// <param name="Start">Where the name starts.</param>
/// <param name="End">Where the name ends.</param>
/// <param name="Kind">What the name is part of, one of <see cref="RenamePlaceKind"/>.</param>
internal sealed record RenamePlace(uint Start, uint End, string Kind);
