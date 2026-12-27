namespace Rustide.Host.Protocol;

/// <summary>
/// Asks which quick actions there are at a place of an open document (QUICKACT-022). The host answers with one
/// <see cref="QuickActionsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text that the place is in.</param>
/// <param name="Start">Where the selection starts, or the place of the caret or the pointer, in UTF-16 code units.</param>
/// <param name="End">Where the selection ends, or the same place again. Fixes are offered for the line that this is on.</param>
internal sealed record QuickActionsRequest(ulong RequestId, string Path, ulong Version, uint Start, uint End) : IMessageToHost;
