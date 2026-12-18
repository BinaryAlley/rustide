using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CompletionRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CompletionOutcome
{
    private CompletionOutcome()
    {
    }

    /// <summary>The list at the position; no entries when nothing is offered there, so the list does not open.</summary>
    /// <param name="Start">Where the word the list completes starts, in UTF-16 code units.</param>
    /// <param name="End">Where it ends.</param>
    /// <param name="Entries">The suggestions, in no particular order.</param>
    /// <param name="IsSuggestionModeRequired">Whether the position asks for suggestion mode, such as while naming a new local.</param>
    public sealed record Completed(uint Start, uint End, IReadOnlyList<CompletionEntry> Entries, bool IsSuggestionModeRequired) : CompletionOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : CompletionOutcome;

    /// <summary>The list could not be made.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : CompletionOutcome;
}
