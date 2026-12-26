using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started without an argument as the frontend starts it for the language services, with the test in
/// the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
internal sealed class LanguageProgram() : HostProgram(mode: null)
{
    /// <summary>Returns the next message of the host; fails when the program ended instead.</summary>
    public async Task<IMessageFromHost> ReceiveAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        return type switch
        {
            "hostReadyNotification" => Read<HostReadyNotification>(body),
            "projectEvaluatedNotification" => Read<ProjectEvaluatedNotification>(body),
            "evaluateProjectsResponse" => Read<EvaluateProjectsResponse>(body),
            "openWorkspaceResponse" => Read<OpenWorkspaceResponse>(body),
            "languageKnowledgeChangedNotification" => Read<LanguageKnowledgeChangedNotification>(body),
            _ => throw new InvalidOperationException($"the host sent a message that loading a solution never sends: {type}"),
        };
    }

    public void Send(EvaluateProjectsRequest request) => SendLine(LineOf("evaluateProjectsRequest", request));

    public void Send(OpenWorkspaceRequest request) => SendLine(LineOf("openWorkspaceRequest", request));

    /// <summary>Ends the program's input, as the frontend does when it closes, and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public Task<(int ExitCode, string[] Lines)> CloseAsync() => EndInputAsync();
}
