using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListDeclarationsRequest"/> ended (GOTOALL-022). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListDeclarationsOutcome
{
    private ListDeclarationsOutcome()
    {
    }

    /// <summary>Everything was told.</summary>
    /// <param name="Revision">The revision of the list that the frontend has now.</param>
    /// <param name="IsWhole">Whether every file with declarations was told, and not only those that changed since the known revision.</param>
    public sealed record Completed(ulong Revision, bool IsWhole) : ListDeclarationsOutcome;

    /// <summary>The request was cancelled, or no solution is open.</summary>
    public sealed record Cancelled : ListDeclarationsOutcome;

    /// <summary>The host could not go on.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : ListDeclarationsOutcome;
}
