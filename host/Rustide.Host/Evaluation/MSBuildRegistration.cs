using System.Diagnostics.CodeAnalysis;
using Microsoft.Build.Locator;
using Rustide.Host.Building;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Makes the MSBuild of a .NET SDK on the machine loadable in this process. It must run before any code that uses
/// MSBuild's types is compiled, so those types live only in <see cref="ProjectEvaluator"/> and in the classes of
/// <c>Building/</c> that <c>SolutionBuild</c> reaches after it.
/// </summary>
internal static class MSBuildRegistration
{
    private static readonly Lock RegistrationLock = new();

    /// <summary>
    /// The folder of the registered .NET SDK, which holds its MSBuild and its other tools; <see langword="null"/> until
    /// one was registered.
    /// </summary>
    public static string? SdkFolder { get; private set; }

    /// <summary>
    /// Registers the MSBuild of the .NET SDK that the <c>dotnet</c> command would use in <paramref name="folder"/>, so that a
    /// <c>global.json</c> there or above applies. Every mode of the host finds the SDK this way: nothing but messages reaches
    /// the frontend, whatever the .NET runtime writes when the SDK is missing. Once registered, later calls keep that registration.
    /// </summary>
    /// <param name="folder">The folder the SDK is chosen for. It need not exist; those above it count then.</param>
    /// <param name="diagnostics">Gets the reason, in the words of the .NET runtime, when there is no SDK.</param>
    /// <param name="cancellationToken">Ends the search.</param>
    /// <returns>Whether MSBuild is registered. When it is not, <see cref="RequestedSdk"/> says what is missing.</returns>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<bool> TryRegisterAsync(string folder, TextWriter diagnostics, CancellationToken cancellationToken)
    {
        if (MSBuildLocator.IsRegistered)
        {
            return true;
        }
        if (RequestedSdk.FindFileAboveTheHost(AppContext.BaseDirectory) is not null)
        {
            return false;
        }
        DirectoryInfo? existing = new(folder);
        while (existing is { Exists: false })
        {
            existing = existing.Parent;
        }
        string place = existing?.FullName ?? folder;
        // Only a missing SDK that a file asks for makes the .NET runtime write, so only then a second process is worth its time.
        if (RequestedSdk.FindFile(place) is null)
        {
            if (TryRegister(place, out string? failure))
            {
                return true;
            }
            await diagnostics.WriteLineAsync(failure).ConfigureAwait(false);
            return false;
        }
        if (await SdkLocator.FindAsync(place, cancellationToken).ConfigureAwait(false) is not { } sdkFolder)
        {
            return false;
        }
        Register(sdkFolder);
        return true;
    }

    /// <summary>
    /// Does the same in this process, at once. When a <c>global.json</c> asks for an SDK that is not installed, the .NET runtime
    /// writes to the standard output of the process, so the host itself uses <see cref="TryRegisterAsync"/>.
    /// </summary>
    /// <param name="solutionFolder">The folder the SDK is chosen for.</param>
    /// <param name="failure">Why no SDK could be registered, when the method returns <see langword="false"/>.</param>
    /// <returns>Whether MSBuild is registered.</returns>
    public static bool TryRegister(string solutionFolder, [NotNullWhen(false)] out string? failure)
    {
        lock (RegistrationLock)
        {
            failure = null;
            if (MSBuildLocator.IsRegistered)
            {
                return true;
            }
            VisualStudioInstance? sdk;
            try
            {
                sdk = SdkLocator.Query(solutionFolder);
            }
            catch (Exception exception)
            {
                failure = $"No .NET SDK could be located for the folder {solutionFolder}: {exception.Message}";
                return false;
            }
            if (sdk is null)
            {
                failure = $"No .NET SDK was found for the folder {solutionFolder}.";
                return false;
            }
            MSBuildLocator.RegisterInstance(sdk);
            SdkFolder = sdk.MSBuildPath;
            return true;
        }
    }

    // Another request may have registered an SDK while this one was looked for; that one stays.
    private static void Register(string sdkFolder)
    {
        lock (RegistrationLock)
        {
            if (!MSBuildLocator.IsRegistered)
            {
                MSBuildLocator.RegisterMSBuildPath(sdkFolder);
                SdkFolder = sdkFolder;
            }
        }
    }
}
