using System.Buffers;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace Rustide.Host.Protocol;

/// <summary>
/// How messages are framed: each one is a line of UTF-8 JSON, <c>{"type":"…","body":{…}}</c>, ending with a line feed.
/// </summary>
internal static class MessageCodec
{
    // JSON escapes only what it must, as the Rust side does: non-ASCII text is written as UTF-8, not as \u escapes.
    private static readonly JsonWriterOptions WriterOptions = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static readonly JsonDocumentOptions DocumentOptions = new() { AllowDuplicateProperties = false };

    /// <summary>Returns <paramref name="message"/> as one line of JSON, ending with a line feed, ready to write.</summary>
    /// <param name="message">The message to encode.</param>
    /// <returns>The line's UTF-8 bytes.</returns>
    /// <exception cref="ArgumentException">Thrown when <paramref name="message"/> is not a message type of the protocol.</exception>
    public static byte[] EncodeLine(IMessageFromHost message)
    {
        (string messageType, JsonTypeInfo bodyTypeInfo) = message switch
        {
            HostReadyNotification => ("hostReadyNotification", (JsonTypeInfo)ProtocolJsonContext.Default.HostReadyNotification),
            ProjectEvaluatedNotification => ("projectEvaluatedNotification", ProtocolJsonContext.Default.ProjectEvaluatedNotification),
            EvaluateProjectsResponse => ("evaluateProjectsResponse", ProtocolJsonContext.Default.EvaluateProjectsResponse),
            OpenWorkspaceResponse => ("openWorkspaceResponse", ProtocolJsonContext.Default.OpenWorkspaceResponse),
            ClassifyResponse => ("classifyResponse", ProtocolJsonContext.Default.ClassifyResponse),
            _ => throw new ArgumentException($"{message.GetType()} is not a message of the protocol.", nameof(message)),
        };
        ArrayBufferWriter<byte> buffer = new();
        using (Utf8JsonWriter writer = new(buffer, WriterOptions))
        {
            writer.WriteStartObject();
            writer.WriteString("type", messageType);
            writer.WritePropertyName("body");
            JsonSerializer.Serialize(writer, message, bodyTypeInfo);
            writer.WriteEndObject();
        }
        buffer.Write("\n"u8);
        return buffer.WrittenSpan.ToArray();
    }

    /// <summary>Reads one line the frontend wrote. A trailing line feed or carriage return is ignored.</summary>
    /// <param name="line">The line to read.</param>
    /// <returns>The message.</returns>
    /// <exception cref="InvalidMessageException">Thrown when the line is not a valid message to the host.</exception>
    public static IMessageToHost DecodeMessageToHost(string line)
    {
        try
        {
            using JsonDocument document = JsonDocument.Parse(line.TrimEnd('\n', '\r'), DocumentOptions);
            (string messageType, JsonElement body) = ReadEnvelope(document.RootElement);
            IMessageToHost? message = messageType switch
            {
                "evaluateProjectsRequest" => body.Deserialize(ProtocolJsonContext.Default.EvaluateProjectsRequest),
                "cancelRequestNotification" => body.Deserialize(ProtocolJsonContext.Default.CancelRequestNotification),
                "openWorkspaceRequest" => body.Deserialize(ProtocolJsonContext.Default.OpenWorkspaceRequest),
                "workspaceClosedNotification" => body.Deserialize(ProtocolJsonContext.Default.WorkspaceClosedNotification),
                "documentOpenedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentOpenedNotification),
                "documentChangedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentChangedNotification),
                "documentClosedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentClosedNotification),
                "classifyRequest" => body.Deserialize(ProtocolJsonContext.Default.ClassifyRequest),
                _ => throw new InvalidMessageException($"unknown message type `{messageType}`"),
            };
            // The JSON reader checks that fields are not null, but not the elements of lists.
            if (message is EvaluateProjectsRequest { ProjectPaths: var projectPaths } && projectPaths.Any(projectPath => projectPath is null))
            {
                throw new InvalidMessageException("the field `projectPaths` holds a null");
            }
            if (message is DocumentChangedNotification { Changes: var changes } && changes.Any(change => change is null))
            {
                throw new InvalidMessageException("the field `changes` holds a null");
            }
            return message ?? throw new InvalidMessageException("the field `body` is null");
        }
        catch (JsonException exception)
        {
            throw new InvalidMessageException(exception.Message, exception);
        }
    }

    private static (string MessageType, JsonElement Body) ReadEnvelope(JsonElement root)
    {
        if (root.ValueKind != JsonValueKind.Object)
        {
            throw new InvalidMessageException($"expected an object with the fields `type` and `body`, found {root.ValueKind}");
        }
        string? messageType = null;
        JsonElement? body = null;
        foreach (JsonProperty property in root.EnumerateObject())
        {
            switch (property.Name)
            {
                case "type" when property.Value.ValueKind == JsonValueKind.String:
                    messageType = property.Value.GetString();
                    break;
                case "type":
                    throw new InvalidMessageException("the field `type` is not a string");
                case "body":
                    body = property.Value;
                    break;
                default:
                    throw new InvalidMessageException($"unknown field `{property.Name}`, expected `type` or `body`");
            }
        }
        if (messageType is null)
        {
            throw new InvalidMessageException("missing field `type`");
        }
        return body is { } presentBody ? (messageType, presentBody) : throw new InvalidMessageException("missing field `body`");
    }
}
