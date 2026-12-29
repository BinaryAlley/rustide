using Microsoft.CodeAnalysis;

namespace Rustide.Host.Languages;

/// <summary>A solution as it was when all its declarations had been told (GOTOALL-022).</summary>
/// <param name="Revision">What the frontend was told to call it.</param>
/// <param name="Solution">The solution. What has not changed since is shared with the open one.</param>
internal sealed record ListedDeclarations(ulong Revision, Solution Solution);
