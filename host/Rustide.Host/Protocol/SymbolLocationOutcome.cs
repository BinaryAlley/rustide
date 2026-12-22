using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="SymbolLocationRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record SymbolLocationOutcome
{
    private SymbolLocationOutcome()
    {
    }

    /// <summary>The places were found.</summary>
    /// <param name="Symbol">The short name of the symbol at the position, empty when there is none.</param>
    /// <param name="Locations">The places, in order; none where there is no symbol at the position or it has no such place in source.</param>
    public sealed record Completed(string Symbol, IReadOnlyList<SymbolLocation> Locations) : SymbolLocationOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : SymbolLocationOutcome;

    /// <summary>The places could not be found.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : SymbolLocationOutcome;
}
