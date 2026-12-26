using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="ListProjectKindsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(NoSdk), "noSdk")]
[JsonDerivedType(typeof(SdkBroughtAlong), "sdkBroughtAlong")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record ListProjectKindsOutcome
{
    private ListProjectKindsOutcome()
    {
    }

    /// <summary>The kinds are known.</summary>
    /// <param name="SdkVersion">The version of the .NET SDK that offers them, such as <c>11.0.101</c>.</param>
    /// <param name="Kinds">The kinds, at most <see cref="ProjectMessageLimits.KindCount"/>.</param>
    /// <param name="LeftOutKindCount">How many kinds are missing, because they are past a limit or cannot be read.</param>
    public sealed record Listed(string SdkVersion, IReadOnlyList<OfferedProjectKind> Kinds, uint LeftOutKindCount) : ListProjectKindsOutcome;

    /// <summary>There is no .NET SDK for the folder.</summary>
    /// <param name="RequestedVersion">The version that a <c>global.json</c> asks for, or <see langword="null"/> when none asks for one.</param>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>; <see langword="null"/> exactly when <paramref name="RequestedVersion"/> is.</param>
    public sealed record NoSdk(string? RequestedVersion, string? GlobalJsonPath) : ListProjectKindsOutcome;

    /// <summary>The <c>global.json</c> that counts for the folder names places of SDKs, and none that lies there is run (NEWPROJ-114).</summary>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>.</param>
    public sealed record SdkBroughtAlong(string GlobalJsonPath) : ListProjectKindsOutcome;

    /// <summary>The frontend cancelled the request.</summary>
    public sealed record Cancelled : ListProjectKindsOutcome;

    /// <summary>The kinds could not be listed.</summary>
    /// <param name="Message">Why, in the words of the SDK.</param>
    public sealed record Failed(string Message) : ListProjectKindsOutcome;
}
