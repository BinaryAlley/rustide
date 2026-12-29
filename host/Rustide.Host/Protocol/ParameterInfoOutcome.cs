using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ParameterInfoRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Described), "described")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ParameterInfoOutcome
{
    private ParameterInfoOutcome()
    {
    }

    /// <summary>The host looked at the position.</summary>
    /// <param name="Call">The call, or <see langword="null"/> where there is none, or none that is known.</param>
    public sealed record Described(DescribedCall? Call) : ParameterInfoOutcome;

    /// <summary>The request was cancelled, or the host no longer has the version it asked about.</summary>
    public sealed record Cancelled : ParameterInfoOutcome;

    /// <summary>The call could not be described.</summary>
    /// <param name="Message">Why, in the words of the tool that failed.</param>
    public sealed record Failed(string Message) : ParameterInfoOutcome;
}
