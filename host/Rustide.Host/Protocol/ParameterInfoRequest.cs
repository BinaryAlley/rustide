namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what the call around a position of an open document expects (PARAMINFO-014). The host answers with one
/// <see cref="ParameterInfoResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text the position refers to.</param>
/// <param name="Position">The caret's position, in UTF-16 code units.</param>
/// <param name="TypedCharacter">
/// The character typed just before the position, a string of one character, or <see langword="null"/> when nothing was typed. A
/// character that is in a text or a comment asks for nothing.
/// </param>
internal sealed record ParameterInfoRequest(ulong RequestId, string Path, ulong Version, uint Position, string? TypedCharacter) : IMessageToHost;
