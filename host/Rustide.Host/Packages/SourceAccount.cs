using System.Net;

namespace Rustide.Host.Packages;

/// <summary>The account of a source, which goes to no other server than its own (NUGET-068).</summary>
/// <param name="server">The address of the source.</param>
/// <param name="account">The account, or <see langword="null"/> when there is none yet.</param>
internal sealed class SourceAccount(Uri server, ICredentials? account) : ICredentials
{
    private volatile ICredentials? _account = account;

    /// <summary>Returns whether <paramref name="address"/> is at the source itself.</summary>
    public bool IsFor(Uri address) => address.Scheme == server.Scheme && address.Host.Equals(server.Host, StringComparison.OrdinalIgnoreCase) && address.Port == server.Port;

    /// <summary>Takes <paramref name="account"/> in place of the one before.</summary>
    public void Replace(ICredentials account) => _account = account;

    /// <inheritdoc/>
    public NetworkCredential? GetCredential(Uri uri, string authType) => IsFor(uri) ? _account?.GetCredential(uri, authType) : null;
}
