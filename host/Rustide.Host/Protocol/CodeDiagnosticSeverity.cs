namespace Rustide.Host.Protocol;

/// <summary>The names of how bad a <see cref="CodeDiagnostic"/> is (DIAG-041).</summary>
internal static class CodeDiagnosticSeverity
{
    /// <summary>The project cannot be built with it.</summary>
    public const string Error = "error";

    /// <summary>It is probably a mistake.</summary>
    public const string Warning = "warning";

    /// <summary>It is worth knowing.</summary>
    public const string Message = "message";
}
