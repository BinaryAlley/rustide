namespace Rustide.Host.Protocol;

/// <summary>The names of the severities of a <see cref="BuildDiagnostic"/>.</summary>
internal static class BuildSeverity
{
    /// <summary>Something is wrong, and the project fails.</summary>
    public const string Error = "error";

    /// <summary>Something may be wrong.</summary>
    public const string Warning = "warning";

    /// <summary>Something worth knowing: a message of high importance that has a code.</summary>
    public const string Message = "message";
}
