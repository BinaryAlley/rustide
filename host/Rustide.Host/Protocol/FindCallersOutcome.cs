using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="FindCallersRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Completed), "completed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record FindCallersOutcome
{
    private FindCallersOutcome()
    {
    }

    /// <summary>The methods were looked for.</summary>
    /// <param name="Callers">The methods, each once for a project; none where no member is declared at the position.</param>
    public sealed record Completed(IReadOnlyList<CallingMethod> Callers) : FindCallersOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : FindCallersOutcome;

    /// <summary>The methods could not be looked for.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : FindCallersOutcome;
}
