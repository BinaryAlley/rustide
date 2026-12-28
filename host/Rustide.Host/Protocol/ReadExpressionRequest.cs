namespace Rustide.Host.Protocol;

/// <summary>
/// Asks what an expression means at the statement where a program is paused, before the debugger evaluates it (EXPREAD-010). It is read as if it stood
/// directly before the statement. The host answers with one <see cref="ReadExpressionResponse"/>.
/// </summary>
/// <param name="RequestId">Identifies this request.</param>
/// <param name="Path">The absolute path of the source file that the frame is in.</param>
/// <param name="Version">The version of the document's text the place refers to, or <see langword="null"/> when the file is not open.</param>
/// <param name="Line">The line of the current statement, counted from 0.</param>
/// <param name="Column">Where the statement starts in its line, in UTF-16 code units, counted from 0.</param>
/// <param name="Expression">The expression as the user typed it.</param>
/// <param name="Value">What the user typed as the new value of the expression, or <see langword="null"/> when nothing is to be set.</param>
internal sealed record ReadExpressionRequest(ulong RequestId, string Path, ulong? Version, uint Line, uint Column, string Expression, string? Value) : IMessageToHost
{
    /// <summary>The most UTF-16 code units of an expression, and of a value.</summary>
    public const int MaximumTextLength = 4_096;
}
