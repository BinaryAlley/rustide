using System.Collections.Concurrent;
using System.Net;

namespace Rustide.Host.Packages;

/// <summary>
/// Sends the requests of one question to a server and watches over the answers: it follows redirections only where NUGET-052 and NUGET-068 allow it, and lets no
/// answer grow without end.
/// </summary>
/// <param name="connections">The connections, which other questions use too.</param>
/// <param name="isSafe">Whether the source is asked over a connection that nobody can listen to, so that everything else has to be too.</param>
/// <param name="end">Ends the reading of answers.</param>
/// <param name="signIn">Gets another account when the source refuses one, or <see langword="null"/> when none may be asked for.</param>
/// <param name="troubles">Takes note of what goes wrong.</param>
internal sealed class SourceHandler(
    HttpMessageHandler connections, bool isSafe, CancellationToken end, SourceSignIn? signIn = null, SourceTroubles? troubles = null) : HttpMessageHandler
{
    /// <summary>Set on a request that no redirection may lead anywhere.</summary>
    public static readonly HttpRequestOptionsKey<bool> StaysHere = new("Rustide.StaysHere");

    /// <summary>How many bytes the answers may have that are read by the current task and those that it starts. Without a value there is only the limit of each answer.</summary>
    public static readonly AsyncLocal<AnswerAllowance?> Allowance = new();

    private const int MaximumRedirectionCount = 10;

    // As often as NuGet does it.
    private const int MaximumSignInCount = 3;

    // NuGet tries oftener by itself, and on some systems each time takes seconds, although nothing listens there.
    private const int MaximumConnectionFailureCount = 2;

    // How often each server could not be reached.
    private readonly ConcurrentDictionary<string, int> _connectionFailures = new(StringComparer.OrdinalIgnoreCase);

    private readonly HttpMessageInvoker _connections = new(connections, disposeHandler: false);

    /// <inheritdoc/>
    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        Uri asked = request.RequestUri!;
        try
        {
            HttpResponseMessage response = await FollowAsync(request, exception => troubles?.Note(asked, exception), cancellationToken).ConfigureAwait(false);
            troubles?.Note(asked, response.StatusCode);
            return response;
        }
        catch (Exception exception) when (!end.IsCancellationRequested)
        {
            troubles?.Note(asked, exception);
            throw;
        }
    }

    /// <inheritdoc/>
    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _connections.Dispose();
        }
        base.Dispose(disposing);
    }

    private async Task<HttpResponseMessage> FollowAsync(HttpRequestMessage request, Action<Exception> fail, CancellationToken cancellationToken)
    {
        if (!IsAllowed(request.RequestUri))
        {
            throw new HttpRequestException(HttpRequestError.InvalidResponse, "The source names an address that is less safe than its own.");
        }
        bool staysHere = request.Options.TryGetValue(StaysHere, out bool stays) && stays;
        HttpResponseMessage response = await SignInAndSendAsync(request, cancellationToken).ConfigureAwait(false);
        // One that is not followed goes back as it is, and is no success for NuGet.
        for (int count = 0; count < MaximumRedirectionCount && !staysHere && TargetOf(response, request.RequestUri!) is { } target && IsAllowed(target); count++)
        {
            response.Dispose();
            request.RequestUri = target;
            // It was made for the server before.
            request.Headers.Authorization = null;
            response = await SignInAndSendAsync(request, cancellationToken).ConfigureAwait(false);
        }
        StreamContent content = new(new AnswerStream(await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false), Allowance.Value ?? new AnswerAllowance(), end, fail));
        foreach ((string name, IEnumerable<string> values) in response.Content.Headers)
        {
            content.Headers.TryAddWithoutValidation(name, values);
        }
        response.Content = content;
        return response;
    }

    // Sends the request, and once more with each other account that the source is given.
    private async Task<HttpResponseMessage> SignInAndSendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        for (int count = 0; ; count++)
        {
            int accountNumber = signIn?.AccountNumber ?? 0;
            HttpResponseMessage response = await SendOnAsync(request, cancellationToken).ConfigureAwait(false);
            if (signIn is null || response.StatusCode != HttpStatusCode.Unauthorized || count == MaximumSignInCount
                || !await signIn.RenewAsync(request.RequestUri!, accountNumber, cancellationToken).ConfigureAwait(false))
            {
                return response;
            }
            response.Dispose();
        }
    }

    private async Task<HttpResponseMessage> SendOnAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        string server = request.RequestUri!.Authority;
        if (_connectionFailures.GetValueOrDefault(server) >= MaximumConnectionFailureCount)
        {
            throw new HttpRequestException(HttpRequestError.ConnectionError, $"No connection could be made to the server {request.RequestUri.Host}.");
        }
        try
        {
            return await _connections.SendAsync(request, cancellationToken).ConfigureAwait(false);
        }
        catch (HttpRequestException exception) when (exception.HttpRequestError is HttpRequestError.ConnectionError or HttpRequestError.NameResolutionError)
        {
            _connectionFailures.AddOrUpdate(server, 1, (_, count) => count + 1);
            throw;
        }
    }

    private static Uri? TargetOf(HttpResponseMessage response, Uri from) =>
        response.StatusCode is HttpStatusCode.MovedPermanently or HttpStatusCode.Found or HttpStatusCode.SeeOther or HttpStatusCode.TemporaryRedirect or HttpStatusCode.PermanentRedirect
        && response.Headers.Location is { } location
            ? new Uri(from, location)
            : null;

    private bool IsAllowed(Uri? address) => address is not null && PackageFields.IsWeb(address) && (!isSafe || address.Scheme == Uri.UriSchemeHttps);
}
