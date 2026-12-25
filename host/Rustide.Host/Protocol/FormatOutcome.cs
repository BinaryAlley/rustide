using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="FormatRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Formatted), "formatted")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record FormatOutcome
{
    private FormatOutcome()
    {
    }

    /// <summary>The code was formatted.</summary>
    /// <param name="Edits">The edits, in order and not overlapping, in the offsets of the version the request named. None when nothing has to change.</param>
    public sealed record Formatted(IReadOnlyList<DocumentChange> Edits) : FormatOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : FormatOutcome;

    /// <summary>The code could not be formatted.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : FormatOutcome;
}
