using System.Net;

namespace Rustide.Host.Packages;

/// <summary>
/// Gets another account for a source that does not take the one it was given, from the credential providers of the user, as a restore does (NUGET-060). They
/// are programs, so nothing is asked before the source has refused.
/// </summary>
/// <param name="server">The address of the source.</param>
/// <param name="account">The account that the connections to the source use.</param>
/// <param name="findAccount">Asks the credential providers for an account at an address. Gives <see langword="null"/> when none has one.</param>
internal sealed class SourceSignIn(Uri server, SourceAccount account, Func<Uri, CancellationToken, Task<ICredentials?>> findAccount)
{
    private readonly SemaphoreSlim _gate = new(1);
    private bool _isRefused;

    /// <summary>How many accounts the source was given since it was first asked. A request that is refused says which one it had.</summary>
    public int AccountNumber { get; private set; }

    /// <summary>Asks for another account after <paramref name="address"/> has refused one.</summary>
    /// <param name="address">The address.</param>
    /// <param name="refusedNumber">The <see cref="AccountNumber"/> before the request was sent.</param>
    /// <param name="cancellationToken">Ends the asking.</param>
    /// <returns>Whether there is another account than the refused one, so that it is worth asking the source again.</returns>
    public async Task<bool> RenewAsync(Uri address, int refusedNumber, CancellationToken cancellationToken)
    {
        if (!account.IsFor(address))
        {
            return false;
        }
        await _gate.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            if (refusedNumber != AccountNumber)
            {
                // Another request that was refused has brought one meanwhile.
                return true;
            }
            if (_isRefused)
            {
                return false;
            }
            if (await AskAsync(cancellationToken).ConfigureAwait(false) is not { } given)
            {
                _isRefused = true;
                return false;
            }
            account.Replace(given);
            AccountNumber++;
            return true;
        }
        finally
        {
            _gate.Release();
        }
    }

    // One that breaks gives no account, and then the source has the last word: it needs signing in.
    private async Task<ICredentials?> AskAsync(CancellationToken cancellationToken)
    {
        try
        {
            return await findAccount(server, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception) when (!cancellationToken.IsCancellationRequested)
        {
            return null;
        }
    }
}
