using System.Net;
using NuGet.Common;
using NuGet.Configuration;
using NuGet.Credentials;
using NuGet.Protocol.Core.Types;
using NuGet.Protocol.Plugins;

namespace Rustide.Host.Packages;

/// <summary>
/// The credential providers of the user for one change that is tried out (NUGET-060). They are looked for and started when a source first wants an account, are never
/// allowed to ask the user, and are ended with the change.
/// </summary>
internal sealed class CredentialPrograms : IDisposable
{
    private readonly PluginManager _programs = new(
        EnvironmentVariableWrapper.Instance,
        new Lazy<IPluginDiscoverer>(() => new PluginDiscoverer()),
        idleTimeout => new PluginFactory(idleTimeout),
        new Lazy<string>(() => NuGetEnvironment.GetFolderPath(NuGetFolderPath.NuGetPluginsCacheDirectory)));

    private readonly CredentialService _providers;

    /// <summary>Finds the providers, none of which is started by that.</summary>
    public CredentialPrograms()
    {
        AsyncLazy<IEnumerable<ICredentialProvider>> found = new(
            () => new SecurePluginCredentialProviderBuilder(_programs, canShowDialog: false, NullLogger.Instance).BuildAllAsync());
        // It says that it handles the default account, so that nobody takes the account of the user of this computer for that of the source (NUGET-059).
        _providers = new CredentialService(found, nonInteractive: true, handlesDefaultCredentials: true);
    }

    /// <summary>Asks the providers for the account of the source at <paramref name="server"/>, after that has refused the one before.</summary>
    /// <returns>The account, or <see langword="null"/> when none of them has one.</returns>
    public async Task<ICredentials?> FindAccountAsync(Uri server, CancellationToken cancellationToken) =>
        await _providers.GetCredentialsAsync(
            server, ProxyCache.Instance.GetProxy(server), CredentialRequestType.Unauthorized, "The package source wants an account.", cancellationToken).ConfigureAwait(false);

    /// <inheritdoc/>
    public void Dispose() => _programs.Dispose();
}
