using System.Globalization;
using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// How the result of a step gets into a text when no literal has exactly its value and its type (EXPREAD-020). The debugger shows a <c>double</c> with 16
/// digits and a <c>float</c> with 8, so these go as their bits, those of a <c>float</c> without a sign, since the debugger has no literal for the lowest <c>int</c>. A number that is smaller than <c>int</c> goes as one, and an enum as its number.
/// </summary>
/// <param name="Before">The text in front of what a step asks, which makes it a value that has a literal.</param>
/// <param name="Behind">The text behind what a step asks.</param>
/// <param name="Back">The text in front of that literal, which makes it the value again. A bracket closes it.</param>
/// <param name="IsRounded">Whether the type has literals, which only what the debugger shows is too short for.</param>
/// <param name="IsArgument">Whether what comes back arrives rightly as an argument, which an enum does not (EXPREAD-021).</param>
internal sealed record NumberCarrier(string Before, string Behind, string Back, bool IsRounded, bool IsArgument)
{
    /// <summary>Returns whether the result of <paramref name="step"/> has to be carried: the literal of a constant is exact.</summary>
    /// <param name="step">The step.</param>
    /// <returns>Whether it has.</returns>
    public bool IsNeededFor(EvaluationStep step) => !IsRounded || step switch
    {
        EvaluationStep.Constant => false,
        EvaluationStep.Choose choice => IsNeededFor(choice.WhenTrue) || IsNeededFor(choice.WhenFalse),
        _ => true,
    };

    /// <summary>Returns <paramref name="step"/> with a result that has a literal, which <see cref="Back"/> makes the value again.</summary>
    /// <param name="step">The step.</param>
    /// <returns>The step, or <see langword="null"/> when it is none whose result can be a number of this type.</returns>
    public EvaluationStep? Carried(EvaluationStep step) => step switch
    {
        EvaluationStep.Constant constant => Carried(constant),
        EvaluationStep.Ask ask => new EvaluationStep.Ask([EvaluationPart.OfText(Before), .. ask.Parts, EvaluationPart.OfText(Behind)], false),
        EvaluationStep.Choose choice => Carried(choice.WhenTrue) is { } whenTrue && Carried(choice.WhenFalse) is { } whenFalse
            ? new EvaluationStep.Choose(choice.Condition, whenTrue, whenFalse)
            : null,
        _ => null,
    };

    private EvaluationStep Carried(EvaluationStep.Constant constant)
    {
        // The literal of a number that is smaller than `int` is an `int` already.
        EvaluationStep asked = IsRounded ? new EvaluationStep.Ask([EvaluationPart.OfText(Before + constant.Value + Behind)], false) : constant;
        string digits = constant.Value.TrimEnd('F');
        return constant.Type switch
        {
            // The lowest whole number, the bits of a zero with a sign, has no literal of its own.
            "double" when BitConverter.DoubleToInt64Bits(double.Parse(digits, CultureInfo.InvariantCulture)) is var bits and not long.MinValue =>
                new EvaluationStep.Constant(string.Create(CultureInfo.InvariantCulture, $"{bits}L"), "long"),
            "float" => new EvaluationStep.Constant(string.Create(CultureInfo.InvariantCulture, $"{BitConverter.SingleToUInt32Bits(float.Parse(digits, CultureInfo.InvariantCulture))}U"), "uint"),
            _ => asked,
        };
    }
}
