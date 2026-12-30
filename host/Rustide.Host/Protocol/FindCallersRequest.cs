namespace Rustide.Host.Protocol;

/// <summary>
/// Asks which methods use the member declared at a position of an open document in their own body and can be tests (REFHINT-033). The host answers
/// with one <see cref="FindCallersResponse"/>, and answers other requests while it searches.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">Where the declared name begins, in UTF-16 code units.</param>
/// <param name="ProjectPaths">The absolute paths of the project files whose methods are of interest.</param>
internal sealed record FindCallersRequest(ulong RequestId, string Path, ulong Version, uint Position, IReadOnlyList<string> ProjectPaths) : IMessageToHost;
