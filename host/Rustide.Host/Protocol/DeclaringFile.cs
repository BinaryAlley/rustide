namespace Rustide.Host.Protocol;

/// <summary>What a source file declares (GOTOALL-022).</summary>
/// <param name="Path">The absolute path of the file.</param>
/// <param name="Declarations">Its types and members in the order of the text; none when it declares nothing any more or left the solution.</param>
internal sealed record DeclaringFile(string Path, IReadOnlyList<Declaration> Declarations);
