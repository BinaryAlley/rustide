using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ClassifyRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Classified), "classified")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ClassifyOutcome
{
    private ClassifyOutcome()
    {
    }

    /// <summary>The range was classified.</summary>
    /// <param name="Ranges">The classified ranges, in order and not overlapping; text no range covers has no classification.</param>
    public sealed record Classified(IReadOnlyList<ClassifiedRange> Ranges) : ClassifyOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : ClassifyOutcome;

    /// <summary>The range could not be classified.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : ClassifyOutcome;
}
