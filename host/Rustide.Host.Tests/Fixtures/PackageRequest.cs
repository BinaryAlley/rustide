using System.Text.Json;
using System.Text.Json.Nodes;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A request to a host for packages, as <c>crates/rustide-host-protocol</c> defines it, without its number and the folder of
/// the solution. The tests write it as JSON, so that they need no type of the host.
/// </summary>
/// <param name="Kind">The name of the request without the word at its end, such as <c>searchPackages</c>.</param>
/// <param name="Fields">The fields.</param>
internal sealed record PackageRequest(string Kind, JsonObject Fields)
{
    /// <summary>The longest time that a request can give a source, for all tests in which the time does not matter.</summary>
    public const int LongestWait = 100_000;

    /// <summary>The requests that ask a source; <see cref="Asking"/> makes one of each.</summary>
    public static readonly string[] AskingKinds = ["searchPackages", "checkPackages", "listPackageVersions", "describePackage", "readPackageText", "readPackageIcon"];

    public static PackageRequest Sources() => new("listPackageSources", []);

    /// <summary>Asks for the configuration files of the solution's folder.</summary>
    public static PackageRequest Files() => new("listPackageFiles", []);

    public static PackageRequest Installed(string projectPath, string restoreFolder) => Make("listInstalledPackages", new { projectPath, restoreFolder });

    public static PackageRequest Search(string text, bool prerelease = false, int skipped = 0, int maximum = 20, string source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("searchPackages", new { sourceName = source, text, shouldIncludePrerelease = prerelease, skippedCount = skipped, maximumCount = maximum, maximumWaitMilliseconds = wait });

    /// <param name="packages">The packages, each as its name, a slash and its version.</param>
    public static PackageRequest Check(string[] packages, string source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("checkPackages", new { sourceName = source, packages = packages.Select(Identity), maximumWaitMilliseconds = wait });

    public static PackageRequest Versions(string packageName, bool prerelease = false, string source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("listPackageVersions", new { sourceName = source, packageName, shouldIncludePrerelease = prerelease, maximumWaitMilliseconds = wait });

    /// <param name="source">The source, or <see langword="null"/> to ask nobody.</param>
    public static PackageRequest Describe(string name, string version, string? source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("describePackage", new { sourceName = source, package = new { name, version }, maximumWaitMilliseconds = wait });

    /// <param name="text">Either <c>readme</c> or <c>license</c>.</param>
    public static PackageRequest Text(string name, string version, string text = "readme", string? source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("readPackageText", new { sourceName = source, package = new { name, version }, text, maximumWaitMilliseconds = wait });

    public static PackageRequest Icon(string name, string version, string? source = PackagePlaces.SourceName, int wait = LongestWait) =>
        Make("readPackageIcon", new { sourceName = source, package = new { name, version }, maximumWaitMilliseconds = wait });

    /// <summary>Returns a request of <paramref name="kind"/>, one of <see cref="AskingKinds"/>, about the package River 1.2.0.</summary>
    public static PackageRequest Asking(string kind, string source = PackagePlaces.SourceName, int wait = LongestWait) => kind switch
    {
        "searchPackages" => Search("River", source: source, wait: wait),
        "checkPackages" => Check(["River/1.2.0"], source, wait),
        "listPackageVersions" => Versions("River", source: source, wait: wait),
        "describePackage" => Describe("River", "1.2.0", source, wait),
        "readPackageText" => Text("River", "1.2.0", source: source, wait: wait),
        "readPackageIcon" => Icon("River", "1.2.0", source, wait),
        _ => throw new ArgumentOutOfRangeException(nameof(kind), kind, "no request that asks a source"),
    };

    /// <summary>Returns a request to try <paramref name="changes"/> out on a project.</summary>
    /// <param name="projectPath">The project file.</param>
    /// <param name="restoreFolder">The folder with the notes of the last restore.</param>
    /// <param name="changes">Each as <c>install River/1.2.0</c>, <c>update River/1.2.0</c> or <c>uninstall River</c>.</param>
    /// <param name="pending">How many batches of output may come before one is taken.</param>
    public static PackageRequest Change(string projectPath, string restoreFolder, string[] changes, uint pending = 16) =>
        Make("preparePackageChange", new { projectPath, restoreFolder, changes = changes.Select(ChangeOf), maximumPendingBatchCount = pending });

    // The first blank ends the word, and the first slash behind it the name, so that a test can also give names and versions that are none.
    private static object ChangeOf(string change) => change.Split(' ', 2) switch
    {
        ["uninstall", var packageName] => new { kind = "uninstall", packageName },
        [var kind, var package] => new { kind, package = Identity(package) },
        _ => throw new ArgumentException($"no change: {change}", nameof(change)),
    };

    private static object Identity(string package) => new { name = package.Split('/')[0], version = package.Split('/')[1] };

    private static PackageRequest Make(string kind, object fields) => new(kind, JsonSerializer.SerializeToNode(fields)!.AsObject());
}
