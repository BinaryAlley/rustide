using System.Diagnostics.CodeAnalysis;
using Microsoft.Build.Locator;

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
    /// <see cref="TryRegister"/> has succeeded.
    /// </summary>
    public static string? SdkFolder { get; private set; }

    /// <summary>
    /// Registers the MSBuild of the .NET SDK that the <c>dotnet</c> command would use in <paramref name="solutionFolder"/>,
    /// so that a <c>global.json</c> there or above applies. Once registered, later calls keep that registration.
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

    /// <summary>
    /// Registers the .NET SDK in <paramref name="sdkFolder"/>, which <see cref="SdkLocator.FindAsync"/> has found. Once
    /// registered, later calls keep that registration.
    /// </summary>
    /// <param name="sdkFolder">The folder of the SDK.</param>
    public static void Register(string sdkFolder)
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
