namespace Rustide.Host.Protocol;

/// <summary>The names of the severities of a <see cref="TestOutput"/>.</summary>
internal static class TestOutputSeverity
{
    /// <summary>Something worth knowing.</summary>
    public const string Information = "information";

    /// <summary>Something may be wrong.</summary>
    public const string Warning = "warning";

    /// <summary>Something is wrong.</summary>
    public const string Error = "error";
}
