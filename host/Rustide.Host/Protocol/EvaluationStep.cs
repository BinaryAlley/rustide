using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>
/// One step of the plan by which the debugger evaluates an expression, with the steps it needs inside of it (EXPREAD-013). Written as an object whose
/// <c>kind</c> names the case.
/// </summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Ask), "ask")]
[JsonDerivedType(typeof(Constant), "constant")]
[JsonDerivedType(typeof(IsNull), "isNull")]
[JsonDerivedType(typeof(Length), "length")]
[JsonDerivedType(typeof(Choose), "choose")]
[JsonDerivedType(typeof(Set), "set")]
internal abstract record EvaluationStep
{
    /// <summary>The most steps that lie inside each other in a plan, the root included.</summary>
    public const int MaximumDepth = 100;

    /// <summary>The most steps that a plan has.</summary>
    public const int MaximumCount = 500;

    private EvaluationStep()
    {
    }

    /// <summary>The debugger evaluates a text.</summary>
    /// <param name="Parts">What the text is made of, in order.</param>
    /// <param name="MayBeException">Whether the value can rightly be an exception. When it cannot and one comes, it was thrown.</param>
    public sealed record Ask(IReadOnlyList<EvaluationPart> Parts, bool MayBeException) : EvaluationStep;

    /// <summary>The value is known, and nothing is asked.</summary>
    /// <param name="Value">The value, a literal as C# writes it.</param>
    /// <param name="Type">The type as C# writes it in short, or <see langword="null"/> for <c>null</c>.</param>
    public sealed record Constant(string Value, string? Type) : EvaluationStep;

    /// <summary>Whether the result of a step is <c>null</c>, as a truth value.</summary>
    /// <param name="Step">The step.</param>
    public sealed record IsNull(EvaluationStep Step) : EvaluationStep;

    /// <summary>The number of elements of an array.</summary>
    /// <param name="Step">The step whose result is the array.</param>
    public sealed record Length(EvaluationStep Step) : EvaluationStep;

    /// <summary>One of two steps, of which only the chosen one runs.</summary>
    /// <param name="Condition">The step whose truth value chooses.</param>
    /// <param name="WhenTrue">The step that runs when the condition is true.</param>
    /// <param name="WhenFalse">The step that runs when the condition is false.</param>
    public sealed record Choose(EvaluationStep Condition, EvaluationStep WhenTrue, EvaluationStep WhenFalse) : EvaluationStep;

    /// <summary>Something gets a new value. It stands only at the root of a plan.</summary>
    /// <param name="Target">The text of what is set.</param>
    /// <param name="Value">The new value. The text of an <see cref="Ask"/> is not asked first, but goes to the debugger as the value.</param>
    public sealed record Set(string Target, EvaluationStep Value) : EvaluationStep;
}
