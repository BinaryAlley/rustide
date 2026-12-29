using System.Text;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>What a <see cref="PackageServer"/> does with a request instead of what it usually does.</summary>
internal abstract record ServerAnswer
{
    /// <summary>Never answers, but keeps the connection.</summary>
    public static ServerAnswer Hang { get; } = new Later(new TaskCompletionSource().Task);

    /// <summary>Ends the connection in the middle of the answer.</summary>
    public static ServerAnswer BreakOff { get; } = new Broken();

    /// <summary>Begins like an answer in JSON and never ends, as fast as the asking side takes it.</summary>
    public static ServerAnswer NeverEnding { get; } = new Endless();

    public static ServerAnswer Text(string body, int status = 200) => new Complete(status, Encoding.UTF8.GetBytes(body), "");

    public static ServerAnswer Status(int status) => Text("""{ "error": "no" }""", status);

    /// <summary>Sends the asking side to <paramref name="address"/>.</summary>
    public static ServerAnswer Redirect(string address) => new Complete(302, [], $"Location: {address}\r\n");

    /// <summary>A whole answer.</summary>
    /// <param name="Code">The status code.</param>
    /// <param name="Body">The content.</param>
    /// <param name="Headers">More header lines, each with its line end.</param>
    public sealed record Complete(int Code, byte[] Body, string Headers) : ServerAnswer;

    /// <summary>The usual answer, once <paramref name="Gate"/> has ended.</summary>
    public sealed record Later(Task Gate) : ServerAnswer;

    /// <summary>The first half of <paramref name="Body"/>, after which nothing more comes, but the connection stays.</summary>
    public sealed record Half(byte[] Body) : ServerAnswer;

    private sealed record Broken : ServerAnswer;

    private sealed record Endless : ServerAnswer;
}
