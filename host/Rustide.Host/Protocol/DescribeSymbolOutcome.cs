using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="DescribeSymbolRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Described), "described")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record DescribeSymbolOutcome
{
    private DescribeSymbolOutcome()
    {
    }

    /// <summary>The host looked at the position.</summary>
    /// <param name="Description">What is known, or <see langword="null"/> where there is nothing to describe.</param>
    public sealed record Described(SymbolDescription? Description) : DescribeSymbolOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : DescribeSymbolOutcome;

    /// <summary>The description could not be made.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : DescribeSymbolOutcome;
}
