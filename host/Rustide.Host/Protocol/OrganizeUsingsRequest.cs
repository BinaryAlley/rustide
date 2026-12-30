namespace Rustide.Host.Protocol;

/// <summary>
/// Asks for the edits that put the using directives of an open document in order (USINGS-040). The host answers with one
/// <see cref="OrganizeUsingsResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the open document.</param>
/// <param name="Version">The version of the document's text that the edits are for.</param>
/// <param name="Action">What is done with the directives, one of <see cref="OrganizeUsingsAction"/>.</param>
/// <param name="SystemFirst">Whether <c>System</c> and the names below it come first, as far as no <c>.editorconfig</c> file says it.</param>
/// <param name="SeparateGroups">Whether groups of directives have an empty line between them, as far as no <c>.editorconfig</c> file says it.</param>
internal sealed record OrganizeUsingsRequest(ulong RequestId, string Path, ulong Version, string Action, bool SystemFirst, bool SeparateGroups) : IMessageToHost;
