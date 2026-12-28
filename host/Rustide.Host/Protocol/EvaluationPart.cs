using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>
/// A piece of the text that an <see cref="EvaluationStep.Ask"/> has the debugger evaluate: an object with either <c>text</c> or <c>step</c>.
/// </summary>
internal sealed record EvaluationPart
{
    private EvaluationPart(string? text, EvaluationStep? step)
    {
        Text = text;
        Step = step;
    }

    /// <summary>Text that stands there as it is, or <see langword="null"/> for a step.</summary>
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public string? Text { get; }

    /// <summary>A step that runs first and whose result stands there as a literal, or <see langword="null"/> for plain text.</summary>
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public EvaluationStep? Step { get; }

    /// <summary>Returns the piece that is <paramref name="text"/>.</summary>
    /// <param name="text">The text.</param>
    /// <returns>The piece.</returns>
    public static EvaluationPart OfText(string text) => new(text, null);

    /// <summary>Returns the piece that is the result of <paramref name="step"/>.</summary>
    /// <param name="step">The step.</param>
    /// <returns>The piece.</returns>
    public static EvaluationPart OfStep(EvaluationStep step) => new(null, step);
}
