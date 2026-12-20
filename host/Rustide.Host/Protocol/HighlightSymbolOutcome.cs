using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="HighlightSymbolRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record HighlightSymbolOutcome
{
    private HighlightSymbolOutcome()
    {
    }

    /// <summary>The places were found.</summary>
    /// <param name="Highlights">The places, in order and without overlaps; none where there is no symbol at the position.</param>
    public sealed record Completed(IReadOnlyList<HighlightedRange> Highlights) : HighlightSymbolOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : HighlightSymbolOutcome;

    /// <summary>The places could not be found.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : HighlightSymbolOutcome;
}
