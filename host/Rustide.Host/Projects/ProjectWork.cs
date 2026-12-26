using System.Globalization;
using System.Runtime.CompilerServices;
using Rustide.Host.Building;
using Rustide.Host.Evaluation;
using Rustide.Host.Protocol;

namespace Rustide.Host.Projects;

/// <summary>
/// Answers a request about projects: checks what can be checked without the .NET SDK, finds the SDK, and only then goes on
/// to <see cref="ProjectKindLister"/> or <see cref="ProjectCreator"/>, which use the SDK's template engine.
/// </summary>
/// <param name="output">Where the plan of a creation goes.</param>
/// <param name="diagnostics">Free-form diagnostics for people: the host's standard error.</param>
internal sealed class ProjectWork(MessageWriter output, TextWriter diagnostics)
{
    /// <summary>Lists the kinds of projects.</summary>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>How the request ended.</returns>
    public async Task<ListProjectKindsOutcome> ListAsync(ListProjectKindsRequest request, CancellationToken cancellationToken)
    {
        try
        {
            SpeakEnglish();
            CheckAbsolute(request.Folder);
            CheckAbsolute(request.CacheFolder);
            CheckAbsolute(request.UserSettingsFolder);
            if (FindFileInTheWay(request.Folder) is { } naming)
            {
                return new ListProjectKindsOutcome.SdkBroughtAlong(naming);
            }
            if (await FindSdkAsync(request.Folder, cancellationToken).ConfigureAwait(false) is not { } sdkFolder)
            {
                (string? globalJson, string? version) = RequestOf(request.Folder);
                return new ListProjectKindsOutcome.NoSdk(version, globalJson);
            }
            cancellationToken.ThrowIfCancellationRequested();
            return await ListWithEngineAsync(sdkFolder, request, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception) when (cancellationToken.IsCancellationRequested)
        {
            return new ListProjectKindsOutcome.Cancelled();
        }
        catch (Exception exception)
        {
            return new ListProjectKindsOutcome.Failed(Describe(exception));
        }
    }

    /// <summary>Creates a project, and an empty solution if one is asked for.</summary>
    /// <param name="request">The request.</param>
    /// <param name="cancellationToken">Ends the work.</param>
    /// <returns>How the request ended.</returns>
    public async Task<CreateProjectOutcome> CreateAsync(CreateProjectRequest request, CancellationToken cancellationToken)
    {
        try
        {
            SpeakEnglish();
            if (ProjectPlaceRule.Refuse(request) is { } refusal)
            {
                return new CreateProjectOutcome.Refused(refusal);
            }
            CheckAbsolute(request.CacheFolder);
            CheckAbsolute(request.UserSettingsFolder);
            if (FindFileInTheWay(request.ProjectFolder) is { } naming)
            {
                return new CreateProjectOutcome.Refused(new CreationRefusal.SdkBroughtAlong(naming));
            }
            (string? globalJson, string? version) = RequestOf(request.ProjectFolder);
            if (await FindSdkAsync(request.ProjectFolder, cancellationToken).ConfigureAwait(false) is not { } sdkFolder)
            {
                return new CreateProjectOutcome.Refused(new CreationRefusal.NoSdk(version, globalJson));
            }
            cancellationToken.ThrowIfCancellationRequested();
            return await CreateWithEngineAsync(sdkFolder, globalJson, request, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception) when (cancellationToken.IsCancellationRequested)
        {
            return new CreateProjectOutcome.Cancelled();
        }
        catch (Exception exception)
        {
            return new CreateProjectOutcome.Failed(Describe(exception));
        }
    }

    /// <summary>Returns the text of a failure for the frontend, which is never empty and never past its limit.</summary>
    public static string Describe(string? message) =>
        string.IsNullOrWhiteSpace(message) ? "The .NET SDK gave no reason." : ProjectText.Cut(message, ProjectMessageLimits.TextLength);

    // The engine gives names in the language of the program, and reads numbers as its culture writes them. This holds for this request only.
    private static void SpeakEnglish()
    {
        CultureInfo.CurrentUICulture = CultureInfo.GetCultureInfo("en");
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
    }

    private static void CheckAbsolute(string? folder)
    {
        if (folder is not null && !Path.IsPathFullyQualified(folder))
        {
            throw new ArgumentException($"The folder is not an absolute path: {folder}");
        }
    }

    // Returns the `global.json` because of which no SDK may be looked for: one that counts for the folder, or one that counts for the host itself.
    private static string? FindFileInTheWay(string folder) =>
        RequestedSdk.FindFileThatNamesPlaces(folder) ?? RequestedSdk.FindFileAboveTheHost(AppContext.BaseDirectory);

    // Returns the `global.json` that asks for an SDK and the version it asks for: both or none.
    private static (string? GlobalJson, string? Version) RequestOf(string folder) =>
        RequestedSdk.Find(folder) is (string file, string version) && ProjectText.Length(version) <= ProjectMessageLimits.NameLength ? (file, version) : (null, null);

    // The type of the exception matters only to people who look for a mistake of ours, so it goes to them.
    private string Describe(Exception exception)
    {
        diagnostics.WriteLine(exception);
        return Describe(exception.Message);
    }

    private async Task<string?> FindSdkAsync(string folder, CancellationToken cancellationToken) =>
        await MSBuildRegistration.TryRegisterAsync(folder, diagnostics, cancellationToken).ConfigureAwait(false) ? MSBuildRegistration.SdkFolder : null;

    // Reaches the types of the engine, so it must not be compiled before the SDK is registered.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static Task<ListProjectKindsOutcome> ListWithEngineAsync(string sdkFolder, ListProjectKindsRequest request, CancellationToken cancellationToken) =>
        ProjectKindLister.ListAsync(sdkFolder, request, cancellationToken);

    // Reaches the types of the engine, so it must not be compiled before the SDK is registered.
    [MethodImpl(MethodImplOptions.NoInlining)]
    private Task<CreateProjectOutcome> CreateWithEngineAsync(string sdkFolder, string? globalJson, CreateProjectRequest request, CancellationToken cancellationToken) =>
        new ProjectCreator(request, globalJson, output).CreateAsync(sdkFolder, cancellationToken);
}
