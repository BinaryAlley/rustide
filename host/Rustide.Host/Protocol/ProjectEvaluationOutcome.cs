using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What evaluating one project produced. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Evaluated), "evaluated")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ProjectEvaluationOutcome
{
    private ProjectEvaluationOutcome()
    {
    }

    /// <summary>The project was evaluated.</summary>
    /// <param name="Project">What the evaluation found.</param>
    public sealed record Evaluated(EvaluatedProject Project) : ProjectEvaluationOutcome;

    /// <summary>The project could not be evaluated.</summary>
    /// <param name="Message">MSBuild's message, passed through unchanged.</param>
    public sealed record Failed(string Message) : ProjectEvaluationOutcome;
}
