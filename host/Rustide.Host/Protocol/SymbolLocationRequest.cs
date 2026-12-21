namespace Rustide.Host.Protocol;

/// <summary>
/// Asks where the symbol at a position of an open document is declared, what it is based on, or what implements it
/// (GODEF-010). The host answers with one <see cref="SymbolLocationResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">A place in the name or directly behind it, in UTF-16 code units.</param>
/// <param name="Relation">Which places to find, one of <see cref="SymbolRelation"/>.</param>
internal sealed record SymbolLocationRequest(ulong RequestId, string Path, ulong Version, uint Position, string Relation) : IMessageToHost;
