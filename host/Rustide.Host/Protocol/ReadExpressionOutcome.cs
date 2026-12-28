using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ReadExpressionRequest"/> ended (EXPREAD-011). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Readable), "readable")]
[JsonDerivedType(typeof(NotEvaluable), "notEvaluable")]
[JsonDerivedType(typeof(Wrong), "wrong")]
[JsonDerivedType(typeof(UnknownPlace), "unknownPlace")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ReadExpressionOutcome
{
    private ReadExpressionOutcome()
    {
    }

    /// <summary>The debugger can evaluate the expression, or set it, by a plan.</summary>
    /// <param name="Symbol">What the outermost operation is, one of <see cref="ExpressionSymbol"/>.</param>
    /// <param name="Type">The type as C# writes it in short, or <see langword="null"/> for none.</param>
    /// <param name="HasEffects">Whether evaluating the expression can change something (EXPREAD-012).</param>
    /// <param name="CanBeSet">Whether a value can be assigned to the expression.</param>
    /// <param name="Plan">What to ask the debugger.</param>
    public sealed record Readable(string Symbol, string? Type, bool HasEffects, bool CanBeSet, EvaluationStep Plan) : ReadExpressionOutcome;

    /// <summary>The expression is right, but the debugger cannot evaluate it.</summary>
    /// <param name="Symbol">What the outermost operation is, one of <see cref="ExpressionSymbol"/>.</param>
    /// <param name="Type">The type as C# writes it in short, or <see langword="null"/> for none.</param>
    /// <param name="HasEffects">Whether evaluating the expression could change something (EXPREAD-012).</param>
    /// <param name="CanBeSet">Whether a value can be assigned to the expression.</param>
    /// <param name="Construct">The first thing in it that cannot be done, one of <see cref="ExpressionConstruct"/>.</param>
    public sealed record NotEvaluable(string Symbol, string? Type, bool HasEffects, bool CanBeSet, string Construct) : ReadExpressionOutcome;

    /// <summary>The compiler refuses the expression or the value.</summary>
    /// <param name="Message">The first error of the compiler, in its words.</param>
    /// <param name="Code">The code of the error, such as <c>CS0103</c>.</param>
    /// <param name="Start">Where the error starts in the text it is in, in UTF-16 code units.</param>
    /// <param name="End">Where the error ends there.</param>
    /// <param name="IsInValue">Whether the text is the value of the request, not its expression.</param>
    public sealed record Wrong(string Message, string Code, uint Start, uint End, bool IsInValue) : ReadExpressionOutcome;

    /// <summary>The host does not know the file, or the line is outside of it.</summary>
    public sealed record UnknownPlace : ReadExpressionOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : ReadExpressionOutcome;

    /// <summary>The expression could not be read.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : ReadExpressionOutcome;
}
