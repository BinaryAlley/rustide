namespace Rustide.Host.Protocol;

/// <summary>
/// The names of why a top-level package is no simple case, so that not everything can be done with it (NUGET-057), in an
/// <see cref="InstalledPackageLevel.TopLevel"/>. It is what the notes of the last restore show; the frontend finds the rest in the text of the project file.
/// </summary>
internal static class PackageObstacle
{
    /// <summary>The .NET SDK brings it (NUGET-036).</summary>
    public const string FromSdk = "fromSdk";


    /// <summary>Only some of the project's frameworks reference it.</summary>
    public const string SomeFrameworks = "someFrameworks";
}
