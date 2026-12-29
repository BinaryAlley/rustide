using System.Net;
using System.Net.Http.Headers;
using Rustide.Host.Packages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Packages;

/// <summary>Tests for how requests to servers are sent on, and for the limits of answers (NUGET-048, NUGET-052 and NUGET-068).</summary>
public sealed class SourceHandlerTests
{
    private static readonly Uri Source = new("https://a.example/index.json");

    /// <summary>Covers NUGET-068: a redirection to a less safe connection is not followed, and neither is one to something that is no server.</summary>
    [Theory]
    [InlineData("https://a.example/", "https://b.example/", true)]
    [InlineData("https://a.example/", "http://b.example/", false)]
    [InlineData("http://a.example/", "https://b.example/", true)]
    [InlineData("http://a.example/", "http://b.example/", true)]
    [InlineData("http://a.example/", "file:///C:/secret.txt", false)]
    public async Task Send_WhenTheServerRedirects_ShouldFollowOnlyWhatIsAsSafe(string from, string to, bool isFollowed)
    {
        // Arrange
        Connections connections = new(request => request.RequestUri!.Host == "a.example" ? RedirectTo(to) : new HttpResponseMessage(HttpStatusCode.OK) { Content = new StringContent("there") });
        using HttpClient client = new(new SourceHandler(connections, from.StartsWith("https", StringComparison.Ordinal), TestContext.Current.CancellationToken));
        client.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Basic", "secret");

        // Act
        using HttpResponseMessage response = await client.GetAsync(from, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(isFollowed ? HttpStatusCode.OK : HttpStatusCode.Found, response.StatusCode);
        Assert.Equal(isFollowed ? ["Basic", null] : ["Basic"], connections.Accounts);
    }

    /// <summary>Covers NUGET-068: a safe source cannot name an address that is less safe either.</summary>
    [Fact]
    public async Task Send_WhenASafeSourceNamesAnUnsafeAddress_ShouldSendNothing()
    {
        // Arrange
        Connections connections = new(_ => new HttpResponseMessage(HttpStatusCode.OK));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken));

        // Act
        await Assert.ThrowsAsync<HttpRequestException>(() => client.GetAsync("http://a.example/", TestContext.Current.CancellationToken));

        // Assert
        Assert.Empty(connections.Accounts);
    }

    /// <summary>Covers NUGET-052: a request that stays here follows nothing.</summary>
    [Fact]
    public async Task Send_WhenTheRequestStaysHere_ShouldNotFollow()
    {
        // Arrange
        Connections connections = new(_ => RedirectTo("https://a.example/other"));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken));
        using HttpRequestMessage request = new(HttpMethod.Get, "https://a.example/");
        request.Options.Set(SourceHandler.StaysHere, true);

        // Act
        using HttpResponseMessage response = await client.SendAsync(request, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(HttpStatusCode.Found, response.StatusCode);
        Assert.Single(connections.Accounts);
    }

    /// <summary>Covers NUGET-048: a server that sends the host in circles is given up.</summary>
    [Fact]
    public async Task Send_WhenTheServerRedirectsWithoutEnd_ShouldGiveUp()
    {
        // Arrange
        Connections connections = new(_ => RedirectTo("https://a.example/"));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken));

        // Act
        using HttpResponseMessage response = await client.GetAsync("https://a.example/", TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(HttpStatusCode.Found, response.StatusCode);
        Assert.InRange(connections.Accounts.Count, 2, 20);
    }

    /// <summary>
    /// Covers NUGET-047: NuGet tries six times to reach a server, and each time can take seconds. A server that could not be reached twice is taken as not
    /// reachable for this question; another one is not.
    /// </summary>
    [Fact]
    public async Task Send_WhenAServerCannotBeReached_ShouldTryTwiceAndNotOftener()
    {
        // Arrange
        Connections connections = new(request => request.RequestUri!.Host == "a.example"
            ? throw new HttpRequestException(HttpRequestError.ConnectionError, "refused")
            : new HttpResponseMessage(HttpStatusCode.OK));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken));

        // Act
        HttpRequestError[] errors = new HttpRequestError[4];
        for (int index = 0; index < errors.Length; index++)
        {
            errors[index] = (await Assert.ThrowsAsync<HttpRequestException>(() => client.GetAsync("https://a.example/", TestContext.Current.CancellationToken))).HttpRequestError;
        }
        int count = connections.Accounts.Count;
        using HttpResponseMessage other = await client.GetAsync("https://b.example/", TestContext.Current.CancellationToken);

        // Assert
        Assert.All(errors, error => Assert.Equal(HttpRequestError.ConnectionError, error));
        Assert.Equal(2, count);
        Assert.Equal(HttpStatusCode.OK, other.StatusCode);
    }

    /// <summary>Covers NUGET-048: an answer up to the limit is read, one byte more is not.</summary>
    [Theory]
    [InlineData(0, true)]
    [InlineData(1, false)]
    public async Task Read_WhenAnAnswerIsLong_ShouldFailPastTheLimit(int more, bool isRead)
    {
        // Arrange
        using AnswerStream answer = new(new MemoryStream(new byte[AnswerAllowance.AnswerLength + more]), new AnswerAllowance(), TestContext.Current.CancellationToken);

        // Act
        Exception? exception = await Record.ExceptionAsync(() => answer.CopyToAsync(Stream.Null, TestContext.Current.CancellationToken));

        // Assert
        Assert.Equal(isRead, exception is null);
        Assert.True(exception is null or InvalidDataException, exception?.ToString());
    }

    /// <summary>Covers NUGET-048: many answers to one question share an allowance.</summary>
    [Fact]
    public void Take_WhenNothingIsLeft_ShouldRefuse()
    {
        // Arrange
        AnswerAllowance allowance = new();

        // Act
        int count = 0;
        while (allowance.TryTake((int)AnswerAllowance.AnswerLength))
        {
            count++;
        }

        // Assert
        Assert.InRange(count, 1, 10);
        Assert.False(allowance.TryTake(1));
    }

    /// <summary>Covers NUGET-048: reading ends with the question, also for those who wait without a token of their own.</summary>
    [Fact]
    public async Task Read_WhenTheQuestionEnds_ShouldEnd()
    {
        // Arrange
        using CancellationTokenSource end = new();
        using AnswerStream answer = new(new Silence(), new AnswerAllowance(), end.Token);
        Task<int> reading = Task.Run(() => answer.Read(new byte[1], 0, 1), TestContext.Current.CancellationToken);

        // Act
        await end.CancelAsync();

        // Assert
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => reading.WaitAsync(TimeSpan.FromMinutes(1), TestContext.Current.CancellationToken));
    }

    /// <summary>Covers NUGET-069: a package has no limit of ours.</summary>
    [Fact]
    public async Task Read_WhenTheAnswerIsAPackage_ShouldReadPastTheLimit()
    {
        // Arrange
        using AnswerStream answer = new(new MemoryStream(new byte[AnswerAllowance.AnswerLength + 1]), AnswerAllowance.ForPackage(), TestContext.Current.CancellationToken);
        using MemoryStream read = new();

        // Act
        await answer.CopyToAsync(read, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(AnswerAllowance.AnswerLength + 1, read.Length);
    }

    /// <summary>Covers NUGET-069: what goes wrong is remembered until the same address is read after all. That something is not there is no trouble.</summary>
    [Fact]
    public async Task Send_WhenAnAddressIsReadInTheEnd_ShouldForgetItsTrouble()
    {
        // Arrange
        Queue<HttpStatusCode> answers = new([HttpStatusCode.InternalServerError, HttpStatusCode.OK, HttpStatusCode.NotFound, HttpStatusCode.Forbidden]);
        SourceTroubles troubles = new();
        using HttpClient client = new(new SourceHandler(
            new Connections(_ => new HttpResponseMessage(answers.Dequeue())), isSafe: true, TestContext.Current.CancellationToken, troubles: troubles));
        List<string?> noted = [];

        // Act
        while (answers.Count > 0)
        {
            using HttpResponseMessage response = await client.GetAsync("https://a.example/", TestContext.Current.CancellationToken);
            noted.Add(troubles.Any);
        }

        // Assert
        Assert.Equal([PackageSourceTrouble.InvalidAnswer, null, null, PackageSourceTrouble.NeedsSigningIn], noted);
    }

    /// <summary>Covers NUGET-060: the credential providers are asked once a source refuses, with the address of the source, and what they give is used from then on.</summary>
    [Fact]
    public async Task Send_WhenTheSourceWantsAnAccount_ShouldAskOnceAndTryAgain()
    {
        // Arrange
        Providers providers = new(new NetworkCredential("user", "given"));
        SourceAccount account = new(Source, null);
        Connections connections = new(_ => new HttpResponseMessage(account.GetCredential(Source, "Basic")?.Password == "given" ? HttpStatusCode.OK : HttpStatusCode.Unauthorized));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken, new SourceSignIn(Source, account, providers.FindAccountAsync)));

        // Act
        using HttpResponseMessage first = await client.GetAsync(Source, TestContext.Current.CancellationToken);
        using HttpResponseMessage second = await client.GetAsync(Source, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal((HttpStatusCode.OK, HttpStatusCode.OK), (first.StatusCode, second.StatusCode));
        Assert.Equal([Source], providers.Asked);
        Assert.Equal(3, connections.Accounts.Count);
    }

    /// <summary>Covers NUGET-060: a source that takes no account does not keep the providers busy, and one who has none is not asked again.</summary>
    [Theory]
    [InlineData(true, 3)]
    [InlineData(false, 1)]
    public async Task Send_WhenNoAccountIsTaken_ShouldGiveUp(bool hasAccount, int askedCount)
    {
        // Arrange
        Providers providers = new(hasAccount ? new NetworkCredential("user", "given") : null);
        Connections connections = new(_ => new HttpResponseMessage(HttpStatusCode.Unauthorized));
        SourceSignIn signIn = new(Source, new SourceAccount(Source, null), providers.FindAccountAsync);
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken, signIn));

        // Act
        using HttpResponseMessage response = await client.GetAsync(Source, TestContext.Current.CancellationToken);
        int count = providers.Asked.Count;
        if (!hasAccount)
        {
            using HttpResponseMessage again = await client.GetAsync(Source, TestContext.Current.CancellationToken);
        }

        // Assert
        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Equal(askedCount, count);
        Assert.Equal(askedCount, providers.Asked.Count);
    }

    /// <summary>Covers NUGET-060 and NUGET-068: another server that wants an account gets none, and no provider is asked for it.</summary>
    [Fact]
    public async Task Send_WhenAnotherServerWantsAnAccount_ShouldAskNobody()
    {
        // Arrange
        Providers providers = new(new NetworkCredential("user", "given"));
        SourceAccount account = new(Source, new NetworkCredential("user", "own"));
        Connections connections = new(request => request.RequestUri!.Host == Source.Host ? RedirectTo("https://b.example/") : new HttpResponseMessage(HttpStatusCode.Unauthorized));
        using HttpClient client = new(new SourceHandler(connections, isSafe: true, TestContext.Current.CancellationToken, new SourceSignIn(Source, account, providers.FindAccountAsync)));

        // Act
        using HttpResponseMessage response = await client.GetAsync(Source, TestContext.Current.CancellationToken);

        // Assert
        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
        Assert.Empty(providers.Asked);
        Assert.Null(account.GetCredential(new Uri("https://b.example/"), "Basic"));
    }

    private static HttpResponseMessage RedirectTo(string address) => new(HttpStatusCode.Found) { Headers = { Location = new Uri(address) } };

    /// <summary>Stands for the connections: notes with which account each request came.</summary>
    private sealed class Connections(Func<HttpRequestMessage, HttpResponseMessage> answer) : HttpMessageHandler
    {
        public List<string?> Accounts { get; } = [];

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            Accounts.Add(request.Headers.Authorization?.Scheme);
            return Task.FromResult(answer(request));
        }
    }

    /// <summary>Stands for the credential providers of the user, and notes for which address they were asked.</summary>
    private sealed class Providers(NetworkCredential? account)
    {
        public List<Uri> Asked { get; } = [];

        public Task<ICredentials?> FindAccountAsync(Uri server, CancellationToken cancellationToken)
        {
            Asked.Add(server);
            return Task.FromResult<ICredentials?>(account);
        }
    }

    /// <summary>An answer of which nothing ever comes.</summary>
    private sealed class Silence : MemoryStream
    {
        public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default)
        {
            await Task.Delay(Timeout.InfiniteTimeSpan, cancellationToken);
            return 0;
        }
    }
}
