using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>
/// What went wrong with the servers of a change while NuGet asked them, and was not made good by another attempt. NuGet itself says it in words only.
/// </summary>
internal sealed class SourceTroubles
{
    private readonly ConcurrentDictionary<Uri, string> _left = new();

    /// <summary>One of <see cref="PackageSourceTrouble"/>, or <see langword="null"/> when every address was read in the end.</summary>
    public string? Any => _left.Values.FirstOrDefault();

    /// <summary>Returns what is wrong with a source when asking it ended with <paramref name="exception"/>.</summary>
    /// <returns>One of <see cref="PackageSourceTrouble"/>.</returns>
    public static string Of(Exception exception)
    {
        // NuGet puts its own exceptions around those that say what happened.
        for (Exception? cause = exception; cause is not null; cause = cause.InnerException)
        {
            switch (cause)
            {
                case HttpRequestException { StatusCode: { } status }:
                    return Of(status);
                case HttpRequestException { HttpRequestError: HttpRequestError.InvalidResponse } or HttpIOException { HttpRequestError: HttpRequestError.InvalidResponse }:
                    return PackageSourceTrouble.InvalidAnswer;
                case HttpRequestException or SocketException or IOException or UnauthorizedAccessException:
                    return PackageSourceTrouble.Unreachable;
                case TimeoutException or OperationCanceledException:
                    return PackageSourceTrouble.TimedOut;
            }
        }
        return PackageSourceTrouble.InvalidAnswer;
    }

    /// <summary>Takes note that asking <paramref name="address"/> failed.</summary>
    public void Note(Uri address, Exception exception) => _left[address] = Of(exception);

    /// <summary>Takes note of how a server began its answer for <paramref name="address"/>. That it does not have something is no trouble.</summary>
    public void Note(Uri address, HttpStatusCode status)
    {
        if (status < HttpStatusCode.Ambiguous || status == HttpStatusCode.NotFound)
        {
            _left.TryRemove(address, out _);
        }
        else
        {
            _left[address] = Of(status);
        }
    }

    private static string Of(HttpStatusCode status) =>
        status is HttpStatusCode.Unauthorized or HttpStatusCode.Forbidden or HttpStatusCode.ProxyAuthenticationRequired ? PackageSourceTrouble.NeedsSigningIn : PackageSourceTrouble.InvalidAnswer;
}
