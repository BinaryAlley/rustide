namespace Rustide.Host.Protocol;

/// <summary>An error, a warning or a message as MSBuild reported it. What MSBuild did not say is <see langword="null"/>.</summary>
/// <param name="Severity">How bad it is, one of the names in <see cref="BuildSeverity"/>.</param>
/// <param name="Code">The code, such as <c>CS0103</c>.</param>
/// <param name="Text">The text, without the place, the severity and the code.</param>
/// <param name="Tool">The task that reported it, such as <c>Csc</c>.</param>
/// <param name="File">The absolute path of the file it is about.</param>
/// <param name="Line">The first line, counted from 1.</param>
/// <param name="Column">The first column, in UTF-16 units counted from 1.</param>
/// <param name="EndLine">The last line, counted from 1.</param>
/// <param name="EndColumn">The column behind the last character, in UTF-16 units counted from 1.</param>
/// <param name="TargetFramework">The target framework the project was being built for.</param>
/// <param name="HelpAddress">The address of its documentation, as the tool gave it.</param>
internal sealed record BuildDiagnostic(
    string Severity,
    string? Code,
    string Text,
    string? Tool,
    string? File,
    uint? Line,
    uint? Column,
    uint? EndLine,
    uint? EndColumn,
    string? TargetFramework,
    string? HelpAddress);
