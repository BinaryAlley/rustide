using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization.Metadata;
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

    /// <summary>The completion responses written so far, in order.</summary>
    public IReadOnlyList<CompletionResponse> CompletionResponses => BodiesOf<CompletionResponse>("completionResponse");

    /// <summary>The answers to requests to count references written so far, in order.</summary>
    public IReadOnlyList<CountReferencesResponse> CountReferencesResponses => BodiesOf<CountReferencesResponse>("countReferencesResponse");

    /// <summary>The answers to requests to highlight a symbol written so far, in order.</summary>
    public IReadOnlyList<HighlightSymbolResponse> HighlightSymbolResponses => BodiesOf<HighlightSymbolResponse>("highlightSymbolResponse");

    /// <summary>The answers to requests to describe a symbol written so far, in order.</summary>
    public IReadOnlyList<DescribeSymbolResponse> DescribeSymbolResponses => BodiesOf<DescribeSymbolResponse>("describeSymbolResponse");

    /// <summary>The answers to requests about the parameters of a call written so far, in order.</summary>
    public IReadOnlyList<ParameterInfoResponse> ParameterInfoResponses => BodiesOf<ParameterInfoResponse>("parameterInfoResponse");

    /// <summary>The answers to requests to find symbol locations written so far, in order.</summary>
    public IReadOnlyList<SymbolLocationResponse> SymbolLocationResponses => BodiesOf<SymbolLocationResponse>("symbolLocationResponse");

    /// <summary>The completion description responses written so far, in order.</summary>
    public IReadOnlyList<CompletionDescriptionResponse> CompletionDescriptionResponses => BodiesOf<CompletionDescriptionResponse>("completionDescriptionResponse");

    /// <summary>The completion commit responses written so far, in order.</summary>
    public IReadOnlyList<CompletionCommitResponse> CompletionCommitResponses => BodiesOf<CompletionCommitResponse>("completionCommitResponse");

    /// <summary>
    /// Returns how the protocol's JSON context reads and writes <typeparamref name="T"/>, failing when the context does
    /// not know the type.
    /// </summary>
    public static JsonTypeInfo<T> TypeInfoOf<T>()
    {
        JsonTypeInfo? typeInfo = ProtocolJsonContext.Default.GetTypeInfo(typeof(T));
        Assert.True(typeInfo is JsonTypeInfo<T>, $"the protocol's JSON context does not know {typeof(T).Name}");
        return (JsonTypeInfo<T>)typeInfo;
    }

    /// <summary>Splits a line into its message type and body. The plan of an expression may have more levels than a reader takes by itself (EXPREAD-013).</summary>
    public static (string Type, JsonNode Body) ParseEnvelope(string line)
    {
        JsonObject envelope = Required(JsonNode.Parse(line, documentOptions: new JsonDocumentOptions { MaxDepth = 1_000 })).AsObject();
        Assert.Equal(["type", "body"], envelope.Select(property => property.Key));
        return (Required(envelope["type"]).GetValue<string>(), Required(envelope["body"]));
    }

    /// <summary>Returns the messages of the type <paramref name="messageType"/> written so far, in order.</summary>
    public IReadOnlyList<T> BodiesOf<T>(string messageType)
        where T : class =>
    [
        .. Lines.Select(ParseEnvelope)
            .Where(envelope => envelope.Type == messageType)
            .Select(envelope => Required(envelope.Body.Deserialize(TypeInfoOf<T>()))),
    ];

    private static T Required<T>(T? value)
        where T : class
    {
        Assert.NotNull(value);
        return value;
    }
}
