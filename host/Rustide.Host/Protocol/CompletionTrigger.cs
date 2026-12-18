using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What made the frontend ask for a completion list. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Invoked), "invoked")]
[JsonDerivedType(typeof(Typed), "typed")]
internal abstract record CompletionTrigger
{
    private CompletionTrigger()
    {
    }

    /// <summary>The user asked for the list (Complete Word, List Members).</summary>
    public sealed record Invoked : CompletionTrigger;

    /// <summary>The user typed a character just before the position.</summary>
    /// <param name="Character">The character, a string of one character.</param>
    public sealed record Typed(string Character) : CompletionTrigger;
}
