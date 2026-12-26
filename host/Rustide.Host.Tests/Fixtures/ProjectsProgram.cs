using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>projects</c> as the frontend starts it each time kinds of projects
/// are listed or a project is created, with the test in the frontend's place. Everything that belongs to a user is in
/// <see cref="MadeProjectKinds.ProfileFolder"/> for it. Disposing it ends the program and everything it started.
/// </summary>
internal sealed class ProjectsProgram(MadeProjectKinds kinds) : HostProgram("projects", kinds.HostVariables)
{
    /// <summary>Returns the line that carries <paramref name="request"/>.</summary>
    public static string LineOf(ListProjectKindsRequest request) => LineOf("listProjectKindsRequest", request);

    /// <summary>Returns the line that carries <paramref name="request"/>.</summary>
    public static string LineOf(CreateProjectRequest request) => LineOf("createProjectRequest", request);

    /// <summary>Lists kinds with a new program, from its start to its end.</summary>
    public static async Task<ListProjectKindsOutcome> ListAsync(MadeProjectKinds kinds, ListProjectKindsRequest request)
    {
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        program.SendLine(LineOf(request));
        return Assert.IsType<ListProjectKindsResponse>(Assert.Single(await program.FollowToTheEndAsync())).Outcome;
    }

    /// <summary>Creates a project with a new program, from its start to its end.</summary>
    public static async Task<ProjectCreationReport> CreateAsync(MadeProjectKinds kinds, CreateProjectRequest request)
    {
        using ProjectsProgram program = new(kinds);
        await program.ReceiveReadyAsync();
        program.SendLine(LineOf(request));
        return new ProjectCreationReport(await program.FollowToTheEndAsync());
    }

    /// <summary>Receives the message with which every host starts.</summary>
    public async Task ReceiveReadyAsync() => Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), await ReceiveAsync());

    /// <summary>Receives until the response, then ends the program's input and checks that it ends without another line.</summary>
    /// <returns>The messages in their order, the response last.</returns>
    public async Task<IReadOnlyList<IMessageFromHost>> FollowToTheEndAsync()
    {
        IReadOnlyList<IMessageFromHost> messages = await FollowAsync();
        (int exitCode, string[] lines) = await CloseAsync();
        Assert.Empty(lines);
        Assert.Equal(0, exitCode);
        return messages;
    }

    /// <summary>Receives until the response.</summary>
    /// <returns>The messages in their order, the response last.</returns>
    public async Task<IReadOnlyList<IMessageFromHost>> FollowAsync()
    {
        List<IMessageFromHost> messages = [];
        while (messages is [] or [.., not (ListProjectKindsResponse or CreateProjectResponse)])
        {
            messages.Add(await ReceiveAsync());
        }
        return messages;
    }

    /// <summary>Returns the next message of the host, which belongs to the request of these tests; fails when the program ended instead.</summary>
    public async Task<IMessageFromHost> ReceiveAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        IMessageFromHost message = type switch
        {
            "hostReadyNotification" => Read<HostReadyNotification>(body),
            "listProjectKindsResponse" => Read<ListProjectKindsResponse>(body),
            "projectCreationPlannedNotification" => Read<ProjectCreationPlannedNotification>(body),
            "createProjectResponse" => Read<CreateProjectResponse>(body),
            _ => throw new InvalidOperationException($"the host sent a message that neither listing kinds nor creating a project sends: {type}"),
        };
        ulong? requestId = message switch
        {
            ListProjectKindsResponse response => response.RequestId,
            ProjectCreationPlannedNotification plan => plan.RequestId,
            CreateProjectResponse response => response.RequestId,
            _ => null,
        };
        Assert.Equal(message is HostReadyNotification ? null : RequestId, requestId);
        return message;
    }

    /// <summary>Ends the program's input, as the frontend does after the response, and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public Task<(int ExitCode, string[] Lines)> CloseAsync() => EndInputAsync();
}
