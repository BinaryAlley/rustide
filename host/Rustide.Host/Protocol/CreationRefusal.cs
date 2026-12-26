using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>Why the host refused to create a project. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(NoSdk), "noSdk")]
[JsonDerivedType(typeof(SdkBroughtAlong), "sdkBroughtAlong")]
[JsonDerivedType(typeof(NotOffered), "notOffered")]
[JsonDerivedType(typeof(InvalidOptionValue), "invalidOptionValue")]
[JsonDerivedType(typeof(MissingOption), "missingOption")]
[JsonDerivedType(typeof(InvalidName), "invalidName")]
[JsonDerivedType(typeof(InvalidFolder), "invalidFolder")]
[JsonDerivedType(typeof(OutsideFolder), "outsideFolder")]
[JsonDerivedType(typeof(AlreadyExists), "alreadyExists")]
[JsonDerivedType(typeof(TooManyFiles), "tooManyFiles")]
[JsonDerivedType(typeof(NoProject), "noProject")]
internal abstract record CreationRefusal
{
    private CreationRefusal()
    {
    }

    /// <summary>There is no .NET SDK for the project's folder.</summary>
    /// <param name="RequestedVersion">The version that a <c>global.json</c> asks for, or <see langword="null"/> when none asks for one.</param>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>; <see langword="null"/> exactly when <paramref name="RequestedVersion"/> is.</param>
    public sealed record NoSdk(string? RequestedVersion, string? GlobalJsonPath) : CreationRefusal;

    /// <summary>The <c>global.json</c> that counts for the project's folder names places of SDKs, and none that lies there is run (NEWPROJ-114).</summary>
    /// <param name="GlobalJsonPath">The absolute path of that <c>global.json</c>.</param>
    public sealed record SdkBroughtAlong(string GlobalJsonPath) : CreationRefusal;

    /// <summary>The .NET SDK that the project's folder chooses does not offer what was asked for.</summary>
    /// <param name="Missing">What is missing, one of <see cref="MissingOffer"/>.</param>
    /// <param name="Name">Its name in the request.</param>
    /// <param name="SdkVersion">The version of the SDK.</param>
    /// <param name="GlobalJsonPath">The absolute path of the <c>global.json</c> that chose the SDK, if one did.</param>
    public sealed record NotOffered(string Missing, string Name, string SdkVersion, string? GlobalJsonPath) : CreationRefusal;

    /// <summary>An option cannot have the value that was chosen.</summary>
    /// <param name="Name">The name of the option.</param>
    public sealed record InvalidOptionValue(string Name) : CreationRefusal;

    /// <summary>The kind demands an option that was not chosen.</summary>
    /// <param name="Name">The name of the option.</param>
    public sealed record MissingOption(string Name) : CreationRefusal;

    /// <summary>The name of the project or of the solution is wrong (NEWPROJ-027, NEWPROJ-028).</summary>
    /// <param name="Name">The name.</param>
    public sealed record InvalidName(string Name) : CreationRefusal;

    /// <summary>The folder of the project or of the solution is not an absolute path, or a file stands there.</summary>
    /// <param name="Path">The path, as the request says it.</param>
    public sealed record InvalidFolder(string Path) : CreationRefusal;

    /// <summary>The kind would write outside the project's folder, or behind a link inside it (NEWPROJ-061).</summary>
    /// <param name="Path">The absolute path of the first such file.</param>
    public sealed record OutsideFolder(string Path) : CreationRefusal;

    /// <summary>Something is already where a file has to go (NEWPROJ-061).</summary>
    /// <param name="Path">The absolute path of the first such file.</param>
    public sealed record AlreadyExists(string Path) : CreationRefusal;

    /// <summary>The kind would write more than <see cref="ProjectMessageLimits.PlannedPathCount"/> files and folders, or too much in them (NEWPROJ-088).</summary>
    public sealed record TooManyFiles : CreationRefusal;

    /// <summary>The kind makes no project file.</summary>
    public sealed record NoProject : CreationRefusal;
}
