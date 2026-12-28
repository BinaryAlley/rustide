namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the edits that give the symbol at a position of an open document a new name (RENAME-028). The host answers with one
/// <see cref="RenameResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">A place in the name or directly behind it, in UTF-16 code units.</param>
/// <param name="IncludeOverloads">Whether the other methods of the same name in the type are renamed too (RENAME-009).</param>
/// <param name="IncludeComments">Whether the name is renamed in comments too.</param>
/// <param name="IncludeStrings">Whether the name is renamed in strings too.</param>
/// <param name="NewName">The new name, without <c>@</c> and without white space around it.</param>
internal sealed record RenameRequest(
    ulong RequestId,
    string Path,
    ulong Version,
    uint Position,
    bool IncludeOverloads,
    bool IncludeComments,
    bool IncludeStrings,
    string NewName) : IMessageToHost;
