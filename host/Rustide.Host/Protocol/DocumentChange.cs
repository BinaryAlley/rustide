namespace Rustide.Host.Protocol;

/// <summary>One replaced range of a document's text, in UTF-16 code units of the text before the change.</summary>
/// <param name="Start">Where the replaced range starts.</param>
/// <param name="End">Where the replaced range ends.</param>
/// <param name="Text">The text that replaces it.</param>
internal sealed record DocumentChange(uint Start, uint End, string Text);
