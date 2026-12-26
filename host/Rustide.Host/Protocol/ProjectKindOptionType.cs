using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>What values a <see cref="ProjectKindOption"/> can have. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Choice), "choice")]
[JsonDerivedType(typeof(YesNo), "yesNo")]
[JsonDerivedType(typeof(Text), "text")]
[JsonDerivedType(typeof(Number), "number")]
internal abstract record ProjectKindOptionType
{
    private ProjectKindOptionType()
    {
    }

    /// <summary>One of several values.</summary>
    /// <param name="Choices">The values, in the kind's order.</param>
    public sealed record Choice(IReadOnlyList<ProjectKindOptionChoice> Choices) : ProjectKindOptionType;

    /// <summary><c>true</c> or <c>false</c>.</summary>
    public sealed record YesNo : ProjectKindOptionType;

    /// <summary>Any text.</summary>
    public sealed record Text : ProjectKindOptionType;

    /// <summary>A number. Which ones the kind takes shows when the project is created.</summary>
    public sealed record Number : ProjectKindOptionType;
}
