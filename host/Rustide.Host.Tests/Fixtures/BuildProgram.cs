using System.Diagnostics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>build</c> as the frontend starts it for each build, with the test
/// in the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
internal sealed class BuildProgram : IDisposable
{
    /// <summary>The request every build of this fixture uses; a program builds once.</summary>
    public const ulong RequestId = 7;

    // Only a guard against a test that never ends; no test asserts how long something takes.
    private static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(3);

    private static readonly UTF8Encoding Utf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    // The variables the frontend does not pass on either, since they would choose another MSBuild than the solution does.
    private static readonly string[] VariablesNotInherited =
        ["DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "MSBUILDNOINPROCNODE"];

    private readonly Process _process;
    private readonly StringBuilder _diagnostics = new();

    /// <param name="variables">More environment variables for the program, such as where the packages are.</param>
    public BuildProgram(params (string Name, string Value)[] variables)
    {
        ProcessStartInfo start = new(Environment.GetEnvironmentVariable("DOTNET_HOST_PATH") ?? "dotnet", [Path.Combine(AppContext.BaseDirectory, "Rustide.Host.dll"), "build"])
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
        foreach ((string name, string value) in variables)
        {
            start.Environment[name] = value;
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

    /// <summary>The priority the program runs at.</summary>
    public ProcessPriorityClass Priority
    {
        get
        {
            _process.Refresh();
            return _process.PriorityClass;
        }
    }

    /// <summary>Returns a request to build <paramref name="solution"/> in its default configuration and platform.</summary>
    public static BuildSolutionRequest RequestFor(BuildSolution solution, string restore = RestoreChoice.Run) => new(
        RequestId, solution.SolutionPath, Configuration: null, Platform: null, MaximumParallelProjectCount: 4, MaximumPendingBatchCount: 16, restore);

    /// <summary>Builds <paramref name="solution"/> with a new program, taking all output at once.</summary>
    public static async Task<BuildReport> BuildAsync(BuildSolution solution)
    {
        using BuildProgram program = new();
        return await program.BuildAsync(RequestFor(solution));
    }

    /// <summary>Runs one build from the ready notification to the response, taking all output at once.</summary>
    public async Task<BuildReport> BuildAsync(BuildSolutionRequest request)
    {
        Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), await ReceiveAsync());
        Send(request);
        return await FollowAsync([]);
    }

    /// <summary>
    /// Receives until the response, telling the host that each batch was taken as soon as it came.
    /// </summary>
    /// <param name="received">The build's messages so far, which the report starts with.</param>
    public async Task<BuildReport> FollowAsync(IEnumerable<IMessageFromHost> received)
    {
        List<IMessageFromHost> messages = [.. received];
        while (messages is [] or [.., not BuildSolutionResponse])
        {
            messages.Add(await ReceiveAsync());
            if (messages[^1] is BuildOutputNotification)
            {
                Send(new BuildOutputTakenNotification(RequestId, 1));
            }
        }
        return new BuildReport(messages);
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
            "buildStartedNotification" => Read<BuildStartedNotification>(body),
            "projectBuildStartedNotification" => Read<ProjectBuildStartedNotification>(body),
            "projectBuildFinishedNotification" => Read<ProjectBuildFinishedNotification>(body),
            "buildOutputNotification" => Read<BuildOutputNotification>(body),
            "buildSolutionResponse" => Read<BuildSolutionResponse>(body),
            _ => throw new InvalidOperationException($"the host sent a message no build sends: {type}"),
        };
    }

    public void Send(BuildSolutionRequest request) => SendLine(
        JsonSerializer.Serialize(new { type = "buildSolutionRequest", body = JsonSerializer.SerializeToNode(request, HostOutput.TypeInfoOf<BuildSolutionRequest>()) }));

    public void Send(BuildOutputTakenNotification taken) => SendLine(
        JsonSerializer.Serialize(new { type = "buildOutputTakenNotification", body = new { requestId = taken.RequestId, batchCount = taken.BatchCount } }));

    public void SendCancellation() => SendLine(JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId = RequestId } }));

    /// <summary>Writes <paramref name="line"/> as it is, for what no well-behaved frontend writes.</summary>
    public void SendLine(string line)
    {
        _process.StandardInput.Write(line + "\n");
        _process.StandardInput.Flush();
    }

    /// <summary>Ends the program's input, as the frontend does after a build, and waits until the program has ended.</summary>
    /// <returns>The program's exit code.</returns>
    public async Task<int> CloseAsync()
    {
        _process.StandardInput.Close();
        // The rest of the output is read, so that the program never waits for a full pipe.
        await _process.StandardOutput.ReadToEndAsync().WaitAsync(WaitLimit);
        await _process.WaitForExitAsync().WaitAsync(WaitLimit);
        return _process.ExitCode;
    }

    /// <summary>Waits until <paramref name="path"/> exists, which a project of the running build writes.</summary>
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
