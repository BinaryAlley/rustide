namespace Rustide.Host.Protocol;

/// <summary>
/// Asks how often what is declared at a position of an open document is used (REFHINT-030). The host answers with one
/// <see cref="CountReferencesResponse"/>, and answers other requests while it counts.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">Where the declared name begins, in UTF-16 code units.</param>
/// <param name="Limit">The largest number of interest: counting stops once there are known to be more places. 0 only asks whether there is any.</param>
internal sealed record CountReferencesRequest(ulong RequestId, string Path, ulong Version, uint Position, uint Limit) : IMessageToHost;
