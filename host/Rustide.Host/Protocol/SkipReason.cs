using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Why a project was not built. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(DependencyFailed), "dependencyFailed")]
[JsonDerivedType(typeof(NotInConfiguration), "notInConfiguration")]
internal abstract record SkipReason
{
    private SkipReason()
    {
    }

    /// <summary>A project it needs, directly or through others, failed.</summary>
    /// <param name="ProjectPath">The absolute path of the project file of the one that failed.</param>
    public sealed record DependencyFailed(string ProjectPath) : SkipReason;

    /// <summary>The solution configuration does not include it.</summary>
    public sealed record NotInConfiguration : SkipReason;
}
