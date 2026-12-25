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
    /// <param name="Edits">
    /// The edits, in order and not overlapping, in the offsets of the version the request named, which is the one the list
    /// was asked for. The frontend carries them forward to the present text (COMPLETION-183).
    /// </param>
    /// <param name="Caret">
    /// Where the caret goes in the text that the edits make of that version, in UTF-16 code units, or <see langword="null"/>
    /// after the last edit's text.
    /// </param>
    public sealed record Committed(IReadOnlyList<DocumentChange> Edits, uint? Caret) : CompletionCommitOutcome;

    /// <summary>
    /// The request was cancelled, the document is not open, the entry is not in the document's latest list, or the version is
    /// not the one that list was asked for.
    /// </summary>
    public sealed record Cancelled : CompletionCommitOutcome;

    /// <summary>The edits could not be made.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : CompletionCommitOutcome;
}
