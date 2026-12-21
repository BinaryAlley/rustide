namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the declarations in a range of an open document that take part in an inheritance relationship, and their
/// targets (INHERIT-031). The host answers with one <see cref="InheritanceMarginResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the range refers to.</param>
/// <param name="Start">Where the range starts, in UTF-16 code units.</param>
/// <param name="End">Where the range ends, in UTF-16 code units.</param>
/// <param name="IncludeGlobalImports">Whether the global imports in scope at the top of the document are listed too.</param>
internal sealed record InheritanceMarginRequest(ulong RequestId, string Path, ulong Version, uint Start, uint End, bool IncludeGlobalImports) : IMessageToHost;
