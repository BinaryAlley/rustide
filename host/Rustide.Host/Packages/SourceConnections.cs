using System.Collections.Concurrent;
using System.Net;
using NuGet.Configuration;

namespace Rustide.Host.Packages;

/// <summary>
/// The open connections to sources, which all requests of a host that ask one source share, because each new one costs much of the time of a search. Nothing
/// here follows a redirection, keeps a cookie or starts a program (NUGET-060); <see cref="SourceHandler"/> does the rest.
/// </summary>
/// <param name="canSignIn">Whether a source can get another account than that of the configuration files later on. Such connections belong to one change.</param>
internal sealed class SourceConnections(bool canSignIn = false) : IDisposable
{
    private readonly ConcurrentDictionary<Key, (HttpClientHandler Handler, SourceAccount Account)> _connections = new();

    /// <summary>Returns the connections for <paramref name="source"/>, a server, and the account that they use, which is that of the configuration files at first.</summary>
    /// <exception cref="PackageFailureException">Thrown when the files hold a password that cannot be read on this computer.</exception>
    public (HttpClientHandler Handler, SourceAccount Account) For(NamedSource source)
    {
        PackageSource server = source.Source;
        string? password;
        ICredentials? account;
        try
        {
            password = server.Credentials?.Password;
            account = server.Credentials is { } held && held.IsValid() ? held.ToICredentials() : null;
        }
        catch (Exception exception)
        {
            // Only Windows can read an encrypted password, and there only the user who wrote it.
            throw new PackageFailureException(new Protocol.PackageFailure.Failed(PlainWords.Limit(
                $"The password that the NuGet configuration files hold for the source {source.Name} cannot be read on this computer: {PlainWords.Describe(exception)}")));
        }
        string certificates = string.Join(' ', server.ClientCertificates?.Select(certificate => certificate.GetCertHashString()) ?? []);
        Key key = new(server.Source, server.Credentials?.Username, password, server.Credentials?.ValidAuthenticationTypesText, certificates, server.DisableTLSCertificateValidation);
        return _connections.GetOrAdd(key, _ => Create(server, account));
    }

    /// <inheritdoc/>
    public void Dispose()
    {
        foreach ((HttpClientHandler handler, _) in _connections.Values)
        {
            handler.Dispose();
        }
    }

    private (HttpClientHandler Handler, SourceAccount Account) Create(PackageSource server, ICredentials? account)
    {
        SourceAccount own = new(server.SourceUri, account);
        bool hasAccount = canSignIn || account is not null;
        HttpClientHandler handler = new()
        {
            AllowAutoRedirect = false,
            UseCookies = false,
            AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate,
            // Without one in the configuration files, NuGet would sign in with that of the user of this computer. That is another account (NUGET-059).
            Credentials = hasAccount ? own : null,
            PreAuthenticate = hasAccount,
        };
        if (ProxyCache.Instance.GetProxy(server.SourceUri) is { } proxy)
        {
            handler.Proxy = proxy;
        }
        if (server.ClientCertificates is { } certificates)
        {
            handler.ClientCertificates.AddRange(certificates.ToArray());
        }
        if (server.DisableTLSCertificateValidation)
        {
            // The configuration files can say so for one source, and then a restore does the same.
            handler.ServerCertificateCustomValidationCallback = HttpClientHandler.DangerousAcceptAnyServerCertificateValidator;
        }
        return (handler, own);
    }

    // Everything that the connections depend on. When the user changes one of these in the files, there are new ones.
    private sealed record Key(string Address, string? Username, string? Password, string? AuthenticationTypes, string Certificates, bool IsAnyCertificateAccepted);
}
