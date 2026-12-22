namespace Rustide.Host.Protocol;

/// <summary>
/// Something that finding or running tests says. A text of the test platform or of a test framework is passed through
/// unchanged and can hold line breaks and control characters; what the host itself says is in our own words.
/// </summary>
/// <param name="Severity">How serious it is, one of the names in <see cref="TestOutputSeverity"/>.</param>
/// <param name="Text">The text to show.</param>
internal sealed record TestOutput(string Severity, string Text);
