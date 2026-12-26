namespace Rustide.Host.Protocol;

/// <summary>A text that is in no document, such as the last line of the Immediate window, and the caret in it (IMMEDIATE-030).</summary>
/// <param name="Text">The text, of one line or several, which are statements that follow each other.</param>
/// <param name="Caret">The caret's position in the text, in UTF-16 code units.</param>
internal sealed record CompletionInput(string Text, uint Caret);
