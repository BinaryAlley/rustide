using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="FindReferencesRequest"/> ended (FINDREF-027). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record FindReferencesOutcome
{
    private FindReferencesOutcome()
    {
    }

    /// <summary>The search ended, and every place it tells was told.</summary>
    /// <param name="Symbol">The short name of the symbol at the position, empty when there is none.</param>
    /// <param name="HasMore">Whether there are more places than the host tells.</param>
    public sealed record Completed(string Symbol, bool HasMore) : FindReferencesOutcome;

    /// <summary>The request was cancelled, or the host does not have the version it asked about.</summary>
    public sealed record Cancelled : FindReferencesOutcome;

    /// <summary>The search could not begin or go on.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : FindReferencesOutcome;
}
