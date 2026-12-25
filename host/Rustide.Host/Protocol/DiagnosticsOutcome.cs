using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="DiagnosticsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record DiagnosticsOutcome
{
    private DiagnosticsOutcome()
    {
    }

    /// <summary>The document was analyzed.</summary>
    /// <param name="Diagnostics">
    /// What was found, in the order of the text; of two that start at the same place the longer is first, then the worse, then
    /// the one whose id comes first. At most 1,000 (DIAG-042).
    /// </param>
    /// <param name="OmittedCount">How many more were found that are left out.</param>
    /// <param name="IsSyntaxOnly">Whether only the syntax was looked at, because it is not known what the document may refer to (DIAG-007).</param>
    public sealed record Completed(IReadOnlyList<CodeDiagnostic> Diagnostics, uint OmittedCount, bool IsSyntaxOnly) : DiagnosticsOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : DiagnosticsOutcome;

    /// <summary>The document could not be analyzed.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : DiagnosticsOutcome;
}
