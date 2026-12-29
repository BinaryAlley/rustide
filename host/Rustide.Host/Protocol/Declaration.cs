namespace Rustide.Host.Protocol;

/// <summary>A type or a member of a type, where a file declares it (GOTOALL-022).</summary>
/// <param name="Name">Its short name. A constructor has the name of its type.</param>
/// <param name="Signature">What a person reads behind the name, such as <c>(string, int)</c>; empty when there is nothing.</param>
/// <param name="Container">The types around it, the outermost first, with a dot between them; empty for a type that is in none.</param>
/// <param name="Icon">What kind of symbol it is, one of <see cref="CompletionEntryKinds"/>.</param>
/// <param name="Line">The line where its name begins, counted from 1.</param>
/// <param name="Column">The column where its name begins, counted from 1 in UTF-16 code units.</param>
internal sealed record Declaration(string Name, string Signature, string Container, string Icon, uint Line, uint Column);
