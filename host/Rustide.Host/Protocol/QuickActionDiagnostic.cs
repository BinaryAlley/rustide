namespace Rustide.Host.Protocol;

/// <summary>The diagnostic that a <see cref="QuickAction"/> fixes (QUICKACT-023).</summary>
/// <param name="Id">Its id, such as <c>CS0246</c>.</param>
/// <param name="Message">What is wrong, in the words of the compiler, at most <see cref="MaximumMessageLength"/> UTF-16 code units.</param>
/// <param name="Start">Where its place starts, in UTF-16 code units.</param>
/// <param name="End">Where its place ends.</param>
internal sealed record QuickActionDiagnostic(string Id, string Message, uint Start, uint End)
{
    /// <summary>The largest length of a message.</summary>
    public const int MaximumMessageLength = 10_000;
}
