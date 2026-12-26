using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>test</c> as the frontend starts it each time tests are found or
/// run, with the test in the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
internal sealed class TestProgram() : HostProgram("test")
{
    /// <summary>Finds tests of <paramref name="solutionPath"/> with a new program, in the default configuration and platform.</summary>
    /// <param name="solutionPath">The solution file.</param>
    /// <param name="projectPaths">The project files to look in, or <see langword="null"/> for all test projects.</param>
    public static async Task<TestReport> DiscoverAsync(string solutionPath, IReadOnlyList<string>? projectPaths = null)
    {
        using TestProgram program = new();
        Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), await program.ReceiveAsync());
        program.Send(new DiscoverTestsRequest(RequestId, solutionPath, Configuration: null, Platform: null, projectPaths));
        return await program.FollowToTheEndAsync();
    }

    /// <summary>Runs tests of <paramref name="solutionPath"/> with a new program, in the default configuration and platform.</summary>
    /// <param name="solutionPath">The solution file.</param>
    /// <param name="projects">What to run, or <see langword="null"/> for all tests of all test projects.</param>
    public static async Task<TestReport> RunAsync(string solutionPath, IReadOnlyList<TestProjectSelection>? projects)
    {
        using TestProgram program = new();
        Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), await program.ReceiveAsync());
        program.Send(new RunTestsRequest(RequestId, solutionPath, Configuration: null, Platform: null, projects));
        return await program.FollowToTheEndAsync();
    }

    /// <summary>Receives until the response, then ends the program's input and checks that it ends without another line.</summary>
    public async Task<TestReport> FollowToTheEndAsync()
    {
        TestReport report = await FollowAsync();
        (int exitCode, string[] lines) = await CloseAsync();
        Assert.Empty(lines);
        Assert.Equal(0, exitCode);
        return report;
    }

    /// <summary>Receives until the response.</summary>
    public async Task<TestReport> FollowAsync()
    {
        List<IMessageFromHost> messages = [];
        while (messages is [] or [.., not (DiscoverTestsResponse or RunTestsResponse)])
        {
            messages.Add(await ReceiveAsync());
        }
        return new TestReport(messages);
    }

    /// <summary>Returns the next message of the host; fails when the program ended instead.</summary>
    public async Task<IMessageFromHost> ReceiveAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        return type switch
        {
            "hostReadyNotification" => Read<HostReadyNotification>(body),
            "testsDiscoveredNotification" => Read<TestsDiscoveredNotification>(body),
            "testRunStartedNotification" => Read<TestRunStartedNotification>(body),
            "testResultsNotification" => Read<TestResultsNotification>(body),
            "testOutputNotification" => Read<TestOutputNotification>(body),
            "discoverTestsResponse" => Read<DiscoverTestsResponse>(body),
            "runTestsResponse" => Read<RunTestsResponse>(body),
            _ => throw new InvalidOperationException($"the host sent a message that neither finding nor running tests sends: {type}"),
        };
    }

    public void Send(DiscoverTestsRequest request) => SendLine(LineOf("discoverTestsRequest", request));

    public void Send(RunTestsRequest request) => SendLine(LineOf("runTestsRequest", request));

    /// <summary>Ends the program's input, as the frontend does after the response, and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public Task<(int ExitCode, string[] Lines)> CloseAsync() => EndInputAsync();
}
