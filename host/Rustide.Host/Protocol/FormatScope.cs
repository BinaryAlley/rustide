using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Which code a <see cref="FormatRequest"/> is about. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Document), "document")]
[JsonDerivedType(typeof(Range), "range")]
[JsonDerivedType(typeof(Pasted), "pasted")]
[JsonDerivedType(typeof(Typed), "typed")]
internal abstract record FormatScope
{
    private FormatScope()
    {
    }

    /// <summary>The whole text.</summary>
    public sealed record Document : FormatScope;

    /// <summary>The selection.</summary>
    /// <param name="Start">Where it starts, in UTF-16 code units.</param>
    /// <param name="End">Where it ends, in UTF-16 code units.</param>
    public sealed record Range(uint Start, uint End) : FormatScope;

    /// <summary>The text that was pasted.</summary>
    /// <param name="Start">Where it starts, in UTF-16 code units.</param>
    /// <param name="End">Where it ends, in UTF-16 code units.</param>
    public sealed record Pasted(uint Start, uint End) : FormatScope;

    /// <summary>What belongs to the character typed last, which the host decides (FORMAT-010).</summary>
    /// <param name="Character">The character: <c>;</c>, <c>}</c>, <c>{</c>, or a line feed for Enter. Another one is answered as failed.</param>
    /// <param name="End">The offset directly behind it in UTF-16 code units; for Enter the caret's place, behind the indentation of the new line.</param>
    public sealed record Typed(string Character, uint End) : FormatScope;
}
