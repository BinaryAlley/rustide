using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CompletionCommitRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Committed), "committed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CompletionCommitOutcome
{
    private CompletionCommitOutcome()
    {
    }

    /// <summary>The edits that commit the entry.</summary>
    /// <param name="Edits">The edits, in order and not overlapping, in the offsets of the version the request named.</param>
    /// <param name="Caret">Where the caret goes in the edited text, in UTF-16 code units, or <see langword="null"/> after the last edit's text.</param>
    public sealed record Committed(IReadOnlyList<DocumentChange> Edits, uint? Caret) : CompletionCommitOutcome;

    /// <summary>The request was cancelled, the host no longer has the version, or the entry is no longer in the latest list.</summary>
    public sealed record Cancelled : CompletionCommitOutcome;

    /// <summary>The edits could not be made.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : CompletionCommitOutcome;
}
