using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Packages;

/// <summary>
/// Tests that no account, password or key of a source leaves the host, and that no credential provider is started (NUGET-044,
/// NUGET-059, NUGET-060 and NUGET-061). Each secret is registered with <see cref="PackagePlaces.Secrets"/>, for which
/// <see cref="PackagesProgram"/> searches every answer and what comes on standard error.
/// </summary>
public sealed class PackageSecretsTests
{
    private const string Credentials = """
        <packageSourceCredentials><Own><add key="Username" value="user-secret" /><add key="ClearTextPassword" value="pass-secret" /></Own></packageSourceCredentials>
        """;

    /// <summary>Covers NUGET-059: the account of the configuration files is used, for every request, and none of it is told.</summary>
    [Fact]
    public async Task Ask_WhenTheConfigurationHasTheAccount_ShouldUseItAndTellNothingOfIt()
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0")) { Account = ("user-secret", "pass-secret") };
        using PackagePlaces places = new(server, Credentials);
        places.Secrets.AddRange(["user-secret", "pass-secret"]);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        List<string> kinds = [];
        foreach (string kind in PackageRequest.AskingKinds)
        {
            kinds.Add((await program.AskAsync(PackageRequest.Asking(kind))).Kind);
        }

        // Assert
        Assert.Equal(["found", "checked", "listed", "described", "read", "read"], kinds);
        await program.EndAsync();
    }

    /// <summary>
    /// Covers NUGET-044 and NUGET-061: NuGet's words about a failure name the address that failed, which holds an account, a key
    /// in its path and one in its query. The answer of the server holds a secret too.
    /// </summary>
    [Theory]
    [InlineData("nobody listens")]
    [InlineData("nonsense")]
    [InlineData("an error")]
    [InlineData("a secret as answer")]
    [InlineData("a redirection that fails")]
    [InlineData("a search that fails")]
    public async Task Ask_WhenASourceFails_ShouldTellNoSecretOfItsAddress(string trouble)
    {
        // Arrange
        PackageServer server = new(new MadePackage("River", "1.2.0"));
        server.Instead = trouble switch
        {
            "nonsense" => _ => ServerAnswer.Text("<html>"),
            "an error" => _ => ServerAnswer.Status(500),
            "a secret as answer" => _ => ServerAnswer.Text("body-secret"),
            "a redirection that fails" => request => request.Path == "elsewhere" ? ServerAnswer.Status(500) : ServerAnswer.Redirect(server.PlaceOf("elsewhere?token=redirect-secret")),
            "a search that fails" => request => request.Path == "search" ? ServerAnswer.Status(500) : null,
            _ => null,
        };
        using PackagePlaces places = new(server);
        string address = server.Address.Replace("http://", "http://user-secret:p%40ss-secret@", StringComparison.Ordinal) + "?key=query-secret";
        places.Configure([(PackagePlaces.SourceName, address)]);
        places.Secrets.AddRange(["user-secret", "p%40ss-secret", "p@ss-secret", "query-secret", "redirect-secret"]);
        if (trouble == "nobody listens")
        {
            server.Dispose();
        }

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("River"));
        server.Dispose();

        // Assert: the name stands where the address stood.
        Assert.StartsWith("source: ", answer.Failure, StringComparison.Ordinal);
        string message = answer.Outcome["failure"]!["message"]!.GetValue<string>();
        Assert.NotEmpty(message);
        Assert.DoesNotContain(server.Origin + "/", message, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>Covers NUGET-061: also in what is said about a source whose name is its address.</summary>
    [Fact]
    public async Task Ask_WhenTheNameOfAFailingSourceIsItsAddress_ShouldTellOnlyTheShortOne()
    {
        // Arrange
        using PackageServer server = new() { Instead = _ => ServerAnswer.Status(500) };
        using PackagePlaces places = new(server);
        places.Configure([(server.Address, server.Address)]);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("River", source: server.Origin));

        // Assert
        Assert.Equal("source: invalidAnswer", answer.Failure);
    }

    /// <summary>Covers NUGET-065: a message past the limit is cut within it.</summary>
    [Fact]
    public async Task Ask_WhenTheMessageOfAFailureIsLong_ShouldKeepToTheLimit()
    {
        // Arrange: NuGet's words name the folder that is not there.
        using PackagePlaces places = new();
        string missing = Path.Combine(places.Folder, string.Join(Path.DirectorySeparatorChar, Enumerable.Repeat(new string('f', 200), 25)));
        places.Configure([(PackagePlaces.SourceName, missing)]);

        // Act
        PackageAnswer answer = await PackagesProgram.AskOnceAsync(places, PackageRequest.Search("River"));

        // Assert
        Assert.StartsWith("source: ", answer.Failure, StringComparison.Ordinal);
        Assert.InRange(answer.Outcome["failure"]!["message"]!.GetValue<string>().EnumerateRunes().Count(), 1, 4_096);
    }

    /// <summary>Covers NUGET-060: a restore would start this provider, as <see cref="PackageServerTests"/> shows; no request of these does.</summary>
    [Fact]
    public async Task Ask_WhenASourceWantsAnAccount_ShouldStartNoCredentialProvider()
    {
        // Arrange
        using PackageServer server = new(MadePackage.WithFiles("River", "1.2.0")) { Account = ("user-secret", "pass-secret") };
        using PackagePlaces places = new(server);
        CredentialTrap trap = new(places);
        using PackagesProgram program = await PackagesProgram.StartAsync(places);

        // Act
        List<string> failures = [];
        foreach (string kind in PackageRequest.AskingKinds)
        {
            failures.Add((await program.AskAsync(PackageRequest.Asking(kind))).Failure);
        }
        await program.EndAsync();

        // Assert
        Assert.All(failures, failure => Assert.Equal("source: needsSigningIn", failure));
        Assert.False(trap.WasStarted, "a credential provider was started");
    }
}
