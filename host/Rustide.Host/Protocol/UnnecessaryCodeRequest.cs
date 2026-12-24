namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the code of an open document that does nothing, so that it can be faded (SYNTAX-092). The host answers with
/// one <see cref="UnnecessaryCodeResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text to analyze.</param>
internal sealed record UnnecessaryCodeRequest(ulong RequestId, string Path, ulong Version) : IMessageToHost;
