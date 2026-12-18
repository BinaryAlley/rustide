using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a project's build ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Succeeded), "succeeded")]
[JsonDerivedType(typeof(Failed), "failed")]
[JsonDerivedType(typeof(UpToDate), "upToDate")]
[JsonDerivedType(typeof(Skipped), "skipped")]
internal abstract record ProjectBuildOutcome
{
    private ProjectBuildOutcome()
    {
    }

    /// <summary>The project was built.</summary>
    public sealed record Succeeded : ProjectBuildOutcome;

    /// <summary>The project could not be built.</summary>
    public sealed record Failed : ProjectBuildOutcome;

    /// <summary>There was nothing to do: no part of the build that writes a file had to run.</summary>
    public sealed record UpToDate : ProjectBuildOutcome;

    /// <summary>The project was not built.</summary>
    /// <param name="Reason">Why.</param>
    public sealed record Skipped(SkipReason Reason) : ProjectBuildOutcome;
}
