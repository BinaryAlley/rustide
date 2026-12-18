namespace Rustide.Host.Protocol;

/// <summary>Something a build says: a line of a tool, or an error, a warning or a message.</summary>
/// <param name="ProjectNumber">The project it belongs to, or <see langword="null"/> when it belongs to the whole build.</param>
/// <param name="Text">The text to show.</param>
/// <param name="Diagnostic">The same as data, when it is an error, a warning or a message.</param>
internal sealed record BuildOutput(uint? ProjectNumber, string Text, BuildDiagnostic? Diagnostic);
