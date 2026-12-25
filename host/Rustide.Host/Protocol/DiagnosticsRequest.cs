namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the errors, warnings and messages of an open document (DIAG-040). The host answers with one
/// <see cref="DiagnosticsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text to analyze.</param>
internal sealed record DiagnosticsRequest(ulong RequestId, string Path, ulong Version) : IMessageToHost;
