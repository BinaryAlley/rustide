namespace Rustide.Host.Protocol;

/// <summary>How the editor writes the white space of a document.</summary>
/// <param name="IndentSize">The columns of one level of indentation, from 1 to 64.</param>
/// <param name="TabSize">The columns from one tab stop to the next, from 1 to 64.</param>
/// <param name="UsesTabs">Whether indentation is written with tabs as far as possible.</param>
/// <param name="LineEnding">How new lines end: a line feed, a carriage return, or both.</param>
internal sealed record FormatStyle(uint IndentSize, uint TabSize, bool UsesTabs, string LineEnding);
