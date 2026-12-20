using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CountReferencesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CountReferencesOutcome
{
    private CountReferencesOutcome()
    {
    }

    /// <summary>The places were counted.</summary>
    /// <param name="Count">The number of places, at most the limit; <see langword="null"/> where nothing is declared at the position.</param>
    /// <param name="HasMore">Whether there are more places than the limit.</param>
    public sealed record Completed(uint? Count, bool HasMore) : CountReferencesOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : CountReferencesOutcome;

    /// <summary>The places could not be counted.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : CountReferencesOutcome;
}
