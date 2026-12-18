using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="CompletionDescriptionRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Described), "described")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record CompletionDescriptionOutcome
{
    private CompletionDescriptionOutcome()
    {
    }

    /// <summary>The description.</summary>
    /// <param name="Parts">The text, in order; a part's text may hold line breaks.</param>
    public sealed record Described(IReadOnlyList<DescriptionPart> Parts) : CompletionDescriptionOutcome;

    /// <summary>The request was cancelled, or the entry is no longer in the document's latest list.</summary>
    public sealed record Cancelled : CompletionDescriptionOutcome;

    /// <summary>The description could not be made.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : CompletionDescriptionOutcome;
}

/// <summary>A piece of a description.</summary>
/// <param name="Text">The text.</param>
/// <param name="Classification">The shared classification name it is colored with as code, or <see langword="null"/> for plain text.</param>
internal sealed record DescriptionPart(string Text, string? Classification);
