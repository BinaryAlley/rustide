using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How an <see cref="InheritanceMarginRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record InheritanceMarginOutcome
{
    private InheritanceMarginOutcome()
    {
    }

    /// <summary>The declarations with relationships in the range were found.</summary>
    /// <param name="Items">The declarations, each on its line, in the order of the text; empty when there are none.</param>
    public sealed record Completed(IReadOnlyList<InheritanceMarginItem> Items) : InheritanceMarginOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : InheritanceMarginOutcome;

    /// <summary>The relationships could not be found.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : InheritanceMarginOutcome;
}
