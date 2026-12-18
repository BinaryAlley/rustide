using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>Captures what the host writes to the frontend, and reads it back as messages.</summary>
internal sealed class HostOutput
{
    private readonly MemoryStream _stream = new();

    public HostOutput()
    {
        Writer = new MessageWriter(_stream);
    }

    /// <summary>The writer the code under test writes to.</summary>
    public MessageWriter Writer { get; }

    /// <summary>Everything written so far, as text.</summary>
    public string Text => Encoding.UTF8.GetString(_stream.ToArray());

    /// <summary>The lines written so far, without their line feeds.</summary>
    public IReadOnlyList<string> Lines => Text.Split('\n', StringSplitOptions.RemoveEmptyEntries);

    /// <summary>The <c>type</c> of each message written so far, in order.</summary>
    public IReadOnlyList<string> MessageTypes => [.. Lines.Select(line => ParseEnvelope(line).Type)];

    /// <summary>The project notifications written so far, in order.</summary>
    public IReadOnlyList<ProjectEvaluatedNotification> ProjectNotifications =>
    [
        .. Lines.Select(ParseEnvelope)
            .Where(envelope => envelope.Type == "projectEvaluatedNotification")
            .Select(envelope => Required(envelope.Body.Deserialize(ProtocolJsonContext.Default.ProjectEvaluatedNotification))),
    ];

    /// <summary>The responses written so far, in order.</summary>
    public IReadOnlyList<EvaluateProjectsResponse> Responses =>
    [
        .. Lines.Select(ParseEnvelope)
            .Where(envelope => envelope.Type == "evaluateProjectsResponse")
            .Select(envelope => Required(envelope.Body.Deserialize(ProtocolJsonContext.Default.EvaluateProjectsResponse))),
    ];

    /// <summary>The classify responses written so far, in order.</summary>
    public IReadOnlyList<ClassifyResponse> ClassifyResponses =>
    [
        .. Lines.Select(ParseEnvelope)
            .Where(envelope => envelope.Type == "classifyResponse")
            .Select(envelope => Required(envelope.Body.Deserialize(ProtocolJsonContext.Default.ClassifyResponse))),
    ];

    /// <summary>The open workspace responses written so far, in order.</summary>
    public IReadOnlyList<OpenWorkspaceResponse> OpenWorkspaceResponses =>
    [
        .. Lines.Select(ParseEnvelope)
            .Where(envelope => envelope.Type == "openWorkspaceResponse")
            .Select(envelope => Required(envelope.Body.Deserialize(ProtocolJsonContext.Default.OpenWorkspaceResponse))),
    ];

    /// <summary>Splits a line into its message type and body.</summary>
    public static (string Type, JsonNode Body) ParseEnvelope(string line)
    {
        JsonObject envelope = Required(JsonNode.Parse(line)).AsObject();
        Assert.Equal(["type", "body"], envelope.Select(property => property.Key));
        return (Required(envelope["type"]).GetValue<string>(), Required(envelope["body"]));
    }

    private static T Required<T>(T? value)
        where T : class
    {
        Assert.NotNull(value);
        return value;
    }
}
