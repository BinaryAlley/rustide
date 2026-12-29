using System.Collections.Concurrent;
using System.Net;
using NuGet.Configuration;

namespace Rustide.Host.Packages;

/// <summary>
/// The open connections to sources, which all requests of a host share, because each new one costs much of the time of a search. Nothing here follows a
/// redirection, keeps a cookie or starts a program (NUGET-060); <see cref="SourceHandler"/> does the rest.
/// </summary>
internal sealed class SourceConnections
{
    private readonly ConcurrentDictionary<Key, HttpClientHandler> _handlers = new();

    /// <summary>Returns the connections for <paramref name="source"/>, a server, with the account that the configuration files hold for it.</summary>
    /// <exception cref="PackageFailureException">Thrown when the files hold a password that cannot be read on this computer.</exception>
    public HttpClientHandler For(NamedSource source)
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
        return _handlers.GetOrAdd(key, _ => Create(server, account));
    }

    private static HttpClientHandler Create(PackageSource server, ICredentials? account)
    {
        HttpClientHandler handler = new()
        {
            AllowAutoRedirect = false,
            UseCookies = false,
            AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate,
            // Without one in the configuration files, NuGet would sign in with that of the user of this computer. That is another account (NUGET-059).
            Credentials = account is null ? null : new SourceAccount(server.SourceUri, account),
            PreAuthenticate = account is not null,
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
        return handler;
    }

    // Everything that the connections depend on. When the user changes one of these in the files, there are new ones.
    private sealed record Key(string Address, string? Username, string? Password, string? AuthenticationTypes, string Certificates, bool IsAnyCertificateAccepted);

    /// <summary>The account of a source, which goes to no other server than its own (NUGET-068).</summary>
    private sealed class SourceAccount(Uri server, ICredentials account) : ICredentials
    {
        public NetworkCredential? GetCredential(Uri uri, string authType) =>
            uri.Scheme == server.Scheme && uri.Host.Equals(server.Host, StringComparison.OrdinalIgnoreCase) && uri.Port == server.Port ? account.GetCredential(uri, authType) : null;
    }
}
