using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How an <see cref="OrganizeUsingsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Organized), "organized")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record OrganizeUsingsOutcome
{
    private OrganizeUsingsOutcome()
    {
    }

    /// <summary>The directives were looked at.</summary>
    /// <param name="Edits">The edits, in order and not overlapping, in the offsets of the version the request named. None when nothing has to change.</param>
    /// <param name="RemovedCount">How many directives the edits remove.</param>
    /// <param name="LeftUndone">What was not done, each at most once, of <see cref="UsingsLeftUndone"/>.</param>
    public sealed record Organized(IReadOnlyList<DocumentChange> Edits, uint RemovedCount, IReadOnlyList<string> LeftUndone) : OrganizeUsingsOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : OrganizeUsingsOutcome;

    /// <summary>The directives could not be organized.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : OrganizeUsingsOutcome;
}
