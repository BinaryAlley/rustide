using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>build</c> as the frontend starts it for each build, with the test
/// in the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
/// <param name="variables">More environment variables for the program, such as where the packages are.</param>
internal sealed class BuildProgram(params (string Name, string Value)[] variables)
    : HostProgram("build", variables.ToDictionary(variable => variable.Name, variable => variable.Value))
{
    /// <summary>Returns a request to build <paramref name="solution"/> in its default configuration and platform.</summary>
    public static BuildSolutionRequest RequestFor(BuildSolution solution, string restore = RestoreChoice.Run) => new(
        RequestId, solution.SolutionPath, Configuration: null, Platform: null, MaximumParallelProjectCount: 4, MaximumPendingBatchCount: 16, restore, BuildTask.Build, ProjectPaths: null);

    /// <summary>Returns a request to do <paramref name="task"/> with the projects called <paramref name="projects"/>, or with all of <paramref name="solution"/>.</summary>
    public static BuildSolutionRequest RequestFor(BuildSolution solution, string task, params string[] projects) =>
        RequestFor(solution) with { Task = task, ProjectPaths = projects is [] ? null : [.. projects.Select(name => solution.PathOf($"{name}/{name}.csproj"))] };

    /// <summary>Builds <paramref name="solution"/> with a new program, taking all output at once.</summary>
    public static async Task<BuildReport> BuildAsync(BuildSolution solution)
    {
        using BuildProgram program = new();
        return await program.BuildAsync(RequestFor(solution));
    }

    /// <summary>Does <paramref name="task"/> with a new program, taking all output at once, as <see cref="RequestFor(BuildSolution, string, string[])"/> says.</summary>
    public static async Task<BuildReport> RunAsync(BuildSolution solution, string task, params string[] projects)
    {
        using BuildProgram program = new();
        return await program.BuildAsync(RequestFor(solution, task, projects));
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
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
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

    public void Send(BuildSolutionRequest request) => SendLine(LineOf("buildSolutionRequest", request));

    public void Send(BuildOutputTakenNotification taken) => SendLine(
        JsonSerializer.Serialize(new { type = "buildOutputTakenNotification", body = new { requestId = taken.RequestId, batchCount = taken.BatchCount } }));

    /// <summary>Ends the program's input, as the frontend does after a build, and waits until the program has ended.</summary>
    /// <returns>The program's exit code.</returns>
    public async Task<int> CloseAsync() => (await CloseAndReadAsync()).ExitCode;

    /// <summary>Ends the program as <see cref="CloseAsync"/> does.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public Task<(int ExitCode, string[] Lines)> CloseAndReadAsync() => EndInputAsync();
}
