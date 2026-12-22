using System.Diagnostics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>test</c> as the frontend starts it each time tests are found or
/// run, with the test in the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
internal sealed class TestProgram : IDisposable
{
    /// <summary>The request every program of this fixture is asked first; a program answers once.</summary>
    public const ulong RequestId = 7;

    // Only a guard against a test that never ends; no test asserts how long something takes.
    private static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(3);

    private static readonly UTF8Encoding Utf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    // The variables the frontend does not pass on either, since they would choose another SDK than the solution does.
    private static readonly string[] VariablesNotInherited =
        ["DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "MSBUILDNOINPROCNODE"];

    private readonly Process _process;
    private readonly StringBuilder _diagnostics = new();

    public TestProgram()
    {
        ProcessStartInfo start = new(Environment.GetEnvironmentVariable("DOTNET_HOST_PATH") ?? "dotnet", [Path.Combine(AppContext.BaseDirectory, "Rustide.Host.dll"), "test"])
        {
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardInputEncoding = Utf8,
            StandardOutputEncoding = Utf8,
            CreateNoWindow = true,
        };
        foreach (string variable in VariablesNotInherited)
        {
            start.Environment.Remove(variable);
        }
        _process = Process.Start(start)!;
        _process.ErrorDataReceived += (_, line) =>
        {
            lock (_diagnostics)
            {
                _diagnostics.AppendLine(line.Data);
            }
        };
        _process.BeginErrorReadLine();
    }

    /// <summary>What the program wrote to its standard error so far.</summary>
    public string Diagnostics
    {
        get
        {
            lock (_diagnostics)
            {
                return _diagnostics.ToString();
            }
        }
    }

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
        string? line = await _process.StandardOutput.ReadLineAsync().WaitAsync(WaitLimit);
        Assert.True(line is not null, $"the host ended; its diagnostics were: {Diagnostics}");
        (string type, JsonNode body) = HostOutput.ParseEnvelope(line);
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

    public void Send(DiscoverTestsRequest request) => SendLine(
        JsonSerializer.Serialize(new { type = "discoverTestsRequest", body = JsonSerializer.SerializeToNode(request, HostOutput.TypeInfoOf<DiscoverTestsRequest>()) }));

    public void Send(RunTestsRequest request) => SendLine(
        JsonSerializer.Serialize(new { type = "runTestsRequest", body = JsonSerializer.SerializeToNode(request, HostOutput.TypeInfoOf<RunTestsRequest>()) }));

    public void SendCancellation() => SendLine(JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId = RequestId } }));

    /// <summary>Writes <paramref name="line"/> as it is, for what no well-behaved frontend writes.</summary>
    public void SendLine(string line)
    {
        _process.StandardInput.Write(line + "\n");
        _process.StandardInput.Flush();
    }

    /// <summary>Ends the program's input, as the frontend does after the response, and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public async Task<(int ExitCode, string[] Lines)> CloseAsync()
    {
        _process.StandardInput.Close();
        // The rest of the output is read, so that the program never waits for a full pipe.
        string rest = await _process.StandardOutput.ReadToEndAsync().WaitAsync(WaitLimit);
        await _process.WaitForExitAsync().WaitAsync(WaitLimit);
        return (_process.ExitCode, rest.Split('\n', StringSplitOptions.RemoveEmptyEntries));
    }

    /// <summary>Waits until <paramref name="path"/> exists, which a test of the running request writes.</summary>
    public async Task WaitForFileAsync(string path)
    {
        using CancellationTokenSource limit = new(WaitLimit);
        while (!File.Exists(path))
        {
            Assert.False(_process.HasExited, $"the host ended; its diagnostics were: {Diagnostics}");
            await Task.Delay(20, limit.Token);
        }
    }

    public void Dispose()
    {
        if (!_process.HasExited)
        {
            _process.Kill(entireProcessTree: true);
            _process.WaitForExit();
        }
        _process.Dispose();
    }

    private static T Read<T>(JsonNode body)
        where T : class => Assert.IsType<T>(body.Deserialize(HostOutput.TypeInfoOf<T>()));
}
