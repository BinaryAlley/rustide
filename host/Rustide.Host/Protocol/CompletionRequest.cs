namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the completion list at a position of an open document. The host answers with one
/// <see cref="CompletionResponse"/>; the list it gives replaces the document's previous one.
/// <para>
/// With an <paramref name="Input"/> it asks for the list of a text that is in no document, completed as if it stood at the
/// position, where a program is paused (specs/debugger/immediate.md, IMMEDIATE-030 to IMMEDIATE-033). The definition in
/// <c>rustide-host-protocol</c> says what is different then.
/// </para>
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">
/// The caret's position, in UTF-16 code units, or with an input the place where the statement begins that the program is
/// paused at, or that a call further up returns to.
/// </param>
/// <param name="Trigger">What made the frontend ask.</param>
/// <param name="Input">The text to complete as if it stood at the position, or <see langword="null"/> to complete the document itself.</param>
internal sealed record CompletionRequest(ulong RequestId, string Path, ulong Version, uint Position, CompletionTrigger Trigger, CompletionInput? Input = null) : IMessageToHost;
