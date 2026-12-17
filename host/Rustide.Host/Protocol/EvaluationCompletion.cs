using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How an <see cref="EvaluateProjectsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record EvaluationCompletion
{
    private EvaluationCompletion()
    {
    }

    /// <summary>Every project was reported, evaluated or failed.</summary>
    public sealed record Completed : EvaluationCompletion;

    /// <summary>The request was cancelled; projects not yet reported never will be.</summary>
    public sealed record Cancelled : EvaluationCompletion;

    /// <summary>No project could be evaluated, for example because no .NET SDK was found.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : EvaluationCompletion;
}
