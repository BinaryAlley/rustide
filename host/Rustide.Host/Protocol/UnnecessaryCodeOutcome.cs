using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How an <see cref="UnnecessaryCodeRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record UnnecessaryCodeOutcome
{
    private UnnecessaryCodeOutcome()
    {
    }

    /// <summary>The document was analyzed.</summary>
    /// <param name="Ranges">
    /// The unnecessary pieces, in the order of the text; of two that begin at the same place the longer one is first. One may
    /// lie inside another, but no two overlap only in part, and none is empty.
    /// </param>
    public sealed record Completed(IReadOnlyList<UnnecessaryRange> Ranges) : UnnecessaryCodeOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : UnnecessaryCodeOutcome;

    /// <summary>The document could not be analyzed.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : UnnecessaryCodeOutcome;
}
