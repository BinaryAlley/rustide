namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the completion list at a position of an open document. The host answers with one
/// <see cref="CompletionResponse"/>; the list it gives replaces the document's previous one.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">The caret's position, in UTF-16 code units.</param>
/// <param name="Trigger">What made the frontend ask.</param>
internal sealed record CompletionRequest(ulong RequestId, string Path, ulong Version, uint Position, CompletionTrigger Trigger) : IMessageToHost;
