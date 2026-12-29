using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Why a request about packages failed. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(NoSdk), "noSdk")]
[JsonDerivedType(typeof(SdkBroughtAlong), "sdkBroughtAlong")]
[JsonDerivedType(typeof(UnknownSource), "unknownSource")]
[JsonDerivedType(typeof(NotMapped), "notMapped")]
[JsonDerivedType(typeof(Source), "source")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record PackageFailure
{
    private PackageFailure()
    {
    }

    /// <summary>There is no .NET SDK for the folder, and so no NuGet (NUGET-049).</summary>
    /// <param name="RequestedVersion">The version that a <c>global.json</c> asks for, or <see langword="null"/> when none asks for one.</param>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>; <see langword="null"/> exactly when <paramref name="RequestedVersion"/> is.</param>
    public sealed record NoSdk(string? RequestedVersion, string? GlobalJsonPath) : PackageFailure;

    /// <summary>The <c>global.json</c> that counts for the folder names places of SDKs, and none that lies there is run (NEWPROJ-114).</summary>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>.</param>
    public sealed record SdkBroughtAlong(string GlobalJsonPath) : PackageFailure;

    /// <summary>The configuration files name no source like this, or it is switched off.</summary>
    public sealed record UnknownSource : PackageFailure;

    /// <summary>The configuration files map the package to other sources, so this one was not asked (NUGET-062).</summary>
    public sealed record NotMapped : PackageFailure;

    /// <summary>The source did not give what was asked for.</summary>
    /// <param name="Trouble">What is wrong with it, one of <see cref="PackageSourceTrouble"/>.</param>
    /// <param name="Message">NuGet's words, without the address of the source, an account or a password (NUGET-061).</param>
    public sealed record Source(string Trouble, string Message) : PackageFailure;

    /// <summary>Something else went wrong, such as a configuration file that cannot be read.</summary>
    /// <param name="Message">Why, in the words of NuGet or the system, without secrets like the above.</param>
    public sealed record Failed(string Message) : PackageFailure;
}
