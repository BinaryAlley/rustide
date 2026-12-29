using System.Globalization;
using Rustide.Host.Building;
using Rustide.Host.Protocol;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Finds the .NET SDK for the folder of a request about projects or packages, whose libraries then run in this process, and says why there is none. An SDK
/// that a folder brings along is never one (NEWPROJ-114).
/// </summary>
internal static class FolderSdk
{
    /// <summary>
    /// Has the libraries of the SDK speak English and write numbers without regard to a country, for the calling method and what it calls. They take the
    /// language of the program otherwise.
    /// </summary>
    public static void SpeakEnglish()
    {
        CultureInfo.CurrentUICulture = CultureInfo.GetCultureInfo("en");
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
    }

    /// <summary>Checks that <paramref name="folder"/>, if there is one, is an absolute path.</summary>
    /// <exception cref="ArgumentException">Thrown when it is not.</exception>
    public static void CheckAbsolute(string? folder)
    {
        if (folder is not null && !Path.IsPathFullyQualified(folder))
        {
            throw new ArgumentException($"The folder is not an absolute path: {folder}");
        }
    }

    /// <summary>Returns the <c>global.json</c> because of which no SDK may be looked for: one that counts for <paramref name="folder"/>, or one that counts for the host itself.</summary>
    public static string? FindFileInTheWay(string folder) =>
        RequestedSdk.FindFileThatNamesPlaces(folder) ?? RequestedSdk.FindFileAboveTheHost(AppContext.BaseDirectory);

    /// <summary>Returns the <c>global.json</c> that asks for an SDK and the version it asks for: both or none.</summary>
    public static (string? GlobalJson, string? Version) RequestOf(string folder) =>
        RequestedSdk.Find(folder) is (string file, string version) && ProjectText.Length(version) <= ProjectMessageLimits.NameLength ? (file, version) : (null, null);

    /// <summary>Finds and registers the SDK. Only when nothing is in the way may it be called (<see cref="FindFileInTheWay"/>).</summary>
    /// <param name="folder">The folder that chooses the SDK.</param>
    /// <param name="diagnostics">Gets the reason, in the words of the .NET runtime, when there is no SDK.</param>
    /// <param name="cancellationToken">Ends the search.</param>
    /// <returns>The folder of the SDK, or <see langword="null"/> when there is none.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<string?> FindAsync(string folder, TextWriter diagnostics, CancellationToken cancellationToken) =>
        await MSBuildRegistration.TryRegisterAsync(folder, diagnostics, cancellationToken).ConfigureAwait(false) ? MSBuildRegistration.SdkFolder : null;
}
