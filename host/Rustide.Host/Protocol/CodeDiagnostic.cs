namespace Rustide.Host.Protocol;

/// <summary>Something that the compiler found in a document.</summary>
/// <param name="Start">Where its place starts, in UTF-16 code units.</param>
/// <param name="Length">The length of its place in UTF-16 code units, which may be 0.</param>
/// <param name="Id">Its id, such as <c>CS0103</c>.</param>
/// <param name="Severity">How bad it is, one of <see cref="CodeDiagnosticSeverity"/>.</param>
/// <param name="Message">What is wrong, in the words of the compiler.</param>
/// <param name="HelpAddress">The address of its help, or <see langword="null"/> when it has none.</param>
internal sealed record CodeDiagnostic(uint Start, uint Length, string Id, string Severity, string Message, string? HelpAddress);
