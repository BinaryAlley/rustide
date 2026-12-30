using System.Buffers;
using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace Rustide.Host.Protocol;

/// <summary>
/// How messages are framed: each one is a line of UTF-8 JSON, <c>{"type":"…","body":{…}}</c>, ending with a line feed.
/// </summary>
internal static class MessageCodec
{
    /// <summary>
    /// The most lists and objects that lie inside each other in a message that is written: three for each step of the deepest plan of an expression, and some for
    /// the message around it (EXPREAD-013). A message that is read has no plan, and the reader refuses more than its own 64.
    /// </summary>
    public const int MaximumDepth = 320;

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
            ProjectPropertiesResponse => ("projectPropertiesResponse", ProtocolJsonContext.Default.ProjectPropertiesResponse),
            OpenWorkspaceResponse => ("openWorkspaceResponse", ProtocolJsonContext.Default.OpenWorkspaceResponse),
            LanguageKnowledgeChangedNotification => ("languageKnowledgeChangedNotification", ProtocolJsonContext.Default.LanguageKnowledgeChangedNotification),
            ClassifyResponse => ("classifyResponse", ProtocolJsonContext.Default.ClassifyResponse),
            CompletionResponse => ("completionResponse", ProtocolJsonContext.Default.CompletionResponse),
            CompletionDescriptionResponse => ("completionDescriptionResponse", ProtocolJsonContext.Default.CompletionDescriptionResponse),
            CompletionCommitResponse => ("completionCommitResponse", ProtocolJsonContext.Default.CompletionCommitResponse),
            CountReferencesResponse => ("countReferencesResponse", ProtocolJsonContext.Default.CountReferencesResponse),
        FindCallersResponse => ("findCallersResponse", ProtocolJsonContext.Default.FindCallersResponse),
            HighlightSymbolResponse => ("highlightSymbolResponse", ProtocolJsonContext.Default.HighlightSymbolResponse),
            DescribeSymbolResponse => ("describeSymbolResponse", ProtocolJsonContext.Default.DescribeSymbolResponse),
            ParameterInfoResponse => ("parameterInfoResponse", ProtocolJsonContext.Default.ParameterInfoResponse),
            InheritanceMarginResponse => ("inheritanceMarginResponse", ProtocolJsonContext.Default.InheritanceMarginResponse),
            SymbolLocationResponse => ("symbolLocationResponse", ProtocolJsonContext.Default.SymbolLocationResponse),
            UnnecessaryCodeResponse => ("unnecessaryCodeResponse", ProtocolJsonContext.Default.UnnecessaryCodeResponse),
            DiagnosticsResponse => ("diagnosticsResponse", ProtocolJsonContext.Default.DiagnosticsResponse),
            QuickActionsResponse => ("quickActionsResponse", ProtocolJsonContext.Default.QuickActionsResponse),
            QuickActionChangesResponse => ("quickActionChangesResponse", ProtocolJsonContext.Default.QuickActionChangesResponse),
            RenamePlacesResponse => ("renamePlacesResponse", ProtocolJsonContext.Default.RenamePlacesResponse),
            RenameResponse => ("renameResponse", ProtocolJsonContext.Default.RenameResponse),
            ReadExpressionResponse => ("readExpressionResponse", ProtocolJsonContext.Default.ReadExpressionResponse),
            FormatResponse => ("formatResponse", ProtocolJsonContext.Default.FormatResponse),
            OrganizeUsingsResponse => ("organizeUsingsResponse", ProtocolJsonContext.Default.OrganizeUsingsResponse),
            ReferencesFoundNotification => ("referencesFoundNotification", ProtocolJsonContext.Default.ReferencesFoundNotification),
            FindReferencesResponse => ("findReferencesResponse", ProtocolJsonContext.Default.FindReferencesResponse),
            DeclarationsFoundNotification => ("declarationsFoundNotification", ProtocolJsonContext.Default.DeclarationsFoundNotification),
            ListDeclarationsResponse => ("listDeclarationsResponse", ProtocolJsonContext.Default.ListDeclarationsResponse),
            BuildStartedNotification => ("buildStartedNotification", ProtocolJsonContext.Default.BuildStartedNotification),
            ProjectBuildStartedNotification => ("projectBuildStartedNotification", ProtocolJsonContext.Default.ProjectBuildStartedNotification),
            BuildOutputNotification => ("buildOutputNotification", ProtocolJsonContext.Default.BuildOutputNotification),
            ProjectBuildFinishedNotification => ("projectBuildFinishedNotification", ProtocolJsonContext.Default.ProjectBuildFinishedNotification),
            BuildSolutionResponse => ("buildSolutionResponse", ProtocolJsonContext.Default.BuildSolutionResponse),
            TestsDiscoveredNotification => ("testsDiscoveredNotification", ProtocolJsonContext.Default.TestsDiscoveredNotification),
            TestRunStartedNotification => ("testRunStartedNotification", ProtocolJsonContext.Default.TestRunStartedNotification),
            TestResultsNotification => ("testResultsNotification", ProtocolJsonContext.Default.TestResultsNotification),
            TestOutputNotification => ("testOutputNotification", ProtocolJsonContext.Default.TestOutputNotification),
            DiscoverTestsResponse => ("discoverTestsResponse", ProtocolJsonContext.Default.DiscoverTestsResponse),
            TestsCollectedNotification => ("testsCollectedNotification", ProtocolJsonContext.Default.TestsCollectedNotification),
            RunTestsResponse => ("runTestsResponse", ProtocolJsonContext.Default.RunTestsResponse),
            ListProjectKindsResponse => ("listProjectKindsResponse", ProtocolJsonContext.Default.ListProjectKindsResponse),
            ProjectCreationPlannedNotification => ("projectCreationPlannedNotification", ProtocolJsonContext.Default.ProjectCreationPlannedNotification),
            CreateProjectResponse => ("createProjectResponse", ProtocolJsonContext.Default.CreateProjectResponse),
            ListPackageSourcesResponse => ("listPackageSourcesResponse", ProtocolJsonContext.Default.ListPackageSourcesResponse),
            ListPackageFilesResponse => ("listPackageFilesResponse", ProtocolJsonContext.Default.ListPackageFilesResponse),
            SearchPackagesResponse => ("searchPackagesResponse", ProtocolJsonContext.Default.SearchPackagesResponse),
            ListInstalledPackagesResponse => ("listInstalledPackagesResponse", ProtocolJsonContext.Default.ListInstalledPackagesResponse),
            CheckPackagesResponse => ("checkPackagesResponse", ProtocolJsonContext.Default.CheckPackagesResponse),
            ListPackageVersionsResponse => ("listPackageVersionsResponse", ProtocolJsonContext.Default.ListPackageVersionsResponse),
            DescribePackageResponse => ("describePackageResponse", ProtocolJsonContext.Default.DescribePackageResponse),
            ReadPackageTextResponse => ("readPackageTextResponse", ProtocolJsonContext.Default.ReadPackageTextResponse),
            ReadPackageIconResponse => ("readPackageIconResponse", ProtocolJsonContext.Default.ReadPackageIconResponse),
            PreparePackageChangeResponse => ("preparePackageChangeResponse", ProtocolJsonContext.Default.PreparePackageChangeResponse),
            DumpReadProgressNotification => ("dumpReadProgressNotification", ProtocolJsonContext.Default.DumpReadProgressNotification),
            ReadDumpResponse => ("readDumpResponse", ProtocolJsonContext.Default.ReadDumpResponse),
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
        return WithLiteralSurrogatePairs(buffer.WrittenSpan);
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
                "projectPropertiesRequest" => body.Deserialize(ProtocolJsonContext.Default.ProjectPropertiesRequest),
                "cancelRequestNotification" => body.Deserialize(ProtocolJsonContext.Default.CancelRequestNotification),
                "openWorkspaceRequest" => body.Deserialize(ProtocolJsonContext.Default.OpenWorkspaceRequest),
                "workspaceClosedNotification" => body.Deserialize(ProtocolJsonContext.Default.WorkspaceClosedNotification),
                "documentOpenedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentOpenedNotification),
                "documentChangedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentChangedNotification),
                "documentClosedNotification" => body.Deserialize(ProtocolJsonContext.Default.DocumentClosedNotification),
                "sourceFilesAddedNotification" => body.Deserialize(ProtocolJsonContext.Default.SourceFilesAddedNotification),
                "sourceFilesChangedNotification" => body.Deserialize(ProtocolJsonContext.Default.SourceFilesChangedNotification),
                "classifyRequest" => body.Deserialize(ProtocolJsonContext.Default.ClassifyRequest),
                "completionRequest" => body.Deserialize(ProtocolJsonContext.Default.CompletionRequest),
                "completionDescriptionRequest" => body.Deserialize(ProtocolJsonContext.Default.CompletionDescriptionRequest),
                "completionCommitRequest" => body.Deserialize(ProtocolJsonContext.Default.CompletionCommitRequest),
                "countReferencesRequest" => body.Deserialize(ProtocolJsonContext.Default.CountReferencesRequest),
            "findCallersRequest" => body.Deserialize(ProtocolJsonContext.Default.FindCallersRequest),
                "highlightSymbolRequest" => body.Deserialize(ProtocolJsonContext.Default.HighlightSymbolRequest),
                "describeSymbolRequest" => body.Deserialize(ProtocolJsonContext.Default.DescribeSymbolRequest),
                "parameterInfoRequest" => body.Deserialize(ProtocolJsonContext.Default.ParameterInfoRequest),
                "inheritanceMarginRequest" => body.Deserialize(ProtocolJsonContext.Default.InheritanceMarginRequest),
                "symbolLocationRequest" => body.Deserialize(ProtocolJsonContext.Default.SymbolLocationRequest),
                "unnecessaryCodeRequest" => body.Deserialize(ProtocolJsonContext.Default.UnnecessaryCodeRequest),
                "diagnosticsRequest" => body.Deserialize(ProtocolJsonContext.Default.DiagnosticsRequest),
                "quickActionsRequest" => body.Deserialize(ProtocolJsonContext.Default.QuickActionsRequest),
                "quickActionChangesRequest" => body.Deserialize(ProtocolJsonContext.Default.QuickActionChangesRequest),
                "renamePlacesRequest" => body.Deserialize(ProtocolJsonContext.Default.RenamePlacesRequest),
                "renameRequest" => body.Deserialize(ProtocolJsonContext.Default.RenameRequest),
                "readExpressionRequest" => body.Deserialize(ProtocolJsonContext.Default.ReadExpressionRequest),
                "formatRequest" => body.Deserialize(ProtocolJsonContext.Default.FormatRequest),
                "organizeUsingsRequest" => body.Deserialize(ProtocolJsonContext.Default.OrganizeUsingsRequest),
                "findReferencesRequest" => body.Deserialize(ProtocolJsonContext.Default.FindReferencesRequest),
                "referencesTakenNotification" => body.Deserialize(ProtocolJsonContext.Default.ReferencesTakenNotification),
                "listDeclarationsRequest" => body.Deserialize(ProtocolJsonContext.Default.ListDeclarationsRequest),
                "declarationsTakenNotification" => body.Deserialize(ProtocolJsonContext.Default.DeclarationsTakenNotification),
                "buildSolutionRequest" => body.Deserialize(ProtocolJsonContext.Default.BuildSolutionRequest),
                "buildOutputTakenNotification" => body.Deserialize(ProtocolJsonContext.Default.BuildOutputTakenNotification),
                "discoverTestsRequest" => body.Deserialize(ProtocolJsonContext.Default.DiscoverTestsRequest),
                "runTestsRequest" => body.Deserialize(ProtocolJsonContext.Default.RunTestsRequest),
                "useTestCollectorsNotification" => body.Deserialize(ProtocolJsonContext.Default.UseTestCollectorsNotification),
                "listProjectKindsRequest" => body.Deserialize(ProtocolJsonContext.Default.ListProjectKindsRequest),
                "createProjectRequest" => body.Deserialize(ProtocolJsonContext.Default.CreateProjectRequest),
                "listPackageSourcesRequest" => body.Deserialize(ProtocolJsonContext.Default.ListPackageSourcesRequest),
                "listPackageFilesRequest" => body.Deserialize(ProtocolJsonContext.Default.ListPackageFilesRequest),
                "searchPackagesRequest" => body.Deserialize(ProtocolJsonContext.Default.SearchPackagesRequest),
                "listInstalledPackagesRequest" => body.Deserialize(ProtocolJsonContext.Default.ListInstalledPackagesRequest),
                "checkPackagesRequest" => body.Deserialize(ProtocolJsonContext.Default.CheckPackagesRequest),
                "listPackageVersionsRequest" => body.Deserialize(ProtocolJsonContext.Default.ListPackageVersionsRequest),
                "describePackageRequest" => body.Deserialize(ProtocolJsonContext.Default.DescribePackageRequest),
                "readPackageTextRequest" => body.Deserialize(ProtocolJsonContext.Default.ReadPackageTextRequest),
                "readPackageIconRequest" => body.Deserialize(ProtocolJsonContext.Default.ReadPackageIconRequest),
                "preparePackageChangeRequest" => body.Deserialize(ProtocolJsonContext.Default.PreparePackageChangeRequest),
                "readDumpRequest" => body.Deserialize(ProtocolJsonContext.Default.ReadDumpRequest),
                _ => throw new InvalidMessageException($"unknown message type `{messageType}`"),
            };
            // The JSON reader checks that fields are not null, but not the elements of lists.
            if (message is EvaluateProjectsRequest { ProjectPaths: var projectPaths } && projectPaths.Any(projectPath => projectPath is null))
            {
                throw new InvalidMessageException("the field `projectPaths` holds a null");
            }
            if (message is SourceFilesAddedNotification { Paths: var addedPaths } && addedPaths.Any(addedPath => addedPath is null))
            {
                throw new InvalidMessageException("the field `paths` holds a null");
            }
            if (message is SourceFilesChangedNotification { Paths: var changedPaths })
            {
                if (changedPaths.Count > SourceFilesChangedNotification.MaximumPathCount)
                {
                    throw new InvalidMessageException($"the field `paths` holds {changedPaths.Count} paths, more than {SourceFilesChangedNotification.MaximumPathCount}");
                }
                if (changedPaths.Any(changedPath => changedPath is null))
                {
                    throw new InvalidMessageException("the field `paths` holds a null");
                }
            }
            if (message is DocumentChangedNotification { Changes: var changes } && changes.Any(change => change is null))
            {
                throw new InvalidMessageException("the field `changes` holds a null");
            }
            if (message is CompletionRequest { Trigger: CompletionTrigger.Typed { Character: var typed } } && !IsOneCharacter(typed))
            {
                throw new InvalidMessageException("the field `character` is not one character");
            }
            if (message is SymbolLocationRequest { Relation: not (SymbolRelation.Definition or SymbolRelation.Base or SymbolRelation.Implementation) } unknownRelation)
            {
                throw new InvalidMessageException($"the field `relation` is not a known relation: `{unknownRelation.Relation}`");
            }
            if (message is QuickActionChangesRequest
                {
                    FixAll: not (null or FixAllScope.Document or FixAllScope.Project or FixAllScope.Solution or FixAllScope.ContainingMember or FixAllScope.ContainingType)
                } unknownScope)
            {
                throw new InvalidMessageException($"the field `fixAll` is not a known scope: `{unknownScope.FixAll}`");
            }
            if (message is CompletionCommitRequest { CommitCharacter: { } committing } && !IsOneCharacter(committing))
            {
                throw new InvalidMessageException("the field `commitCharacter` is not one character");
            }
            if (message is ParameterInfoRequest { TypedCharacter: { } typedCharacter } && !IsOneCharacter(typedCharacter))
            {
                throw new InvalidMessageException("the field `typedCharacter` is not one character");
            }
            if (message is BuildSolutionRequest { MaximumParallelProjectCount: 0 } or BuildSolutionRequest { MaximumPendingBatchCount: 0 } or BuildOutputTakenNotification { BatchCount: 0 }
                or ReferencesTakenNotification { BatchCount: 0 } or DeclarationsTakenNotification { BatchCount: 0 })
            {
                throw new InvalidMessageException("a number that must be at least 1 is 0");
            }
            if (message is BuildSolutionRequest { Restore: not (RestoreChoice.Run or RestoreChoice.LeaveOut or RestoreChoice.Only) } unknownChoice)
            {
                throw new InvalidMessageException($"the field `restore` is not a known choice: `{unknownChoice.Restore}`");
            }
            if (message is BuildSolutionRequest { Task: not (BuildTask.Build or BuildTask.Rebuild or BuildTask.Clean or BuildTask.Pack) } unknownTask)
            {
                throw new InvalidMessageException($"the field `task` is not a known task: `{unknownTask.Task}`");
            }
            if ((message as BuildSolutionRequest)?.UnloadedProjectPaths?.Contains(null!) == true || (message as OpenWorkspaceRequest)?.UnloadedProjectPaths?.Contains(null!) == true)
            {
                throw new InvalidMessageException("the field `unloadedProjectPaths` holds a null");
            }
            if (message is BuildSolutionRequest { ProjectPaths: { } built } && (built.Count == 0 || built.Any(projectPath => projectPath is null)))
            {
                throw new InvalidMessageException("the field `projectPaths` is empty or holds a null");
            }
            if (((message as DiscoverTestsRequest)?.ProjectPaths ?? (message as FindCallersRequest)?.ProjectPaths)?.Contains(null!) == true)
            {
                throw new InvalidMessageException("the field `projectPaths` holds a null");
            }
            if (message is RunTestsRequest { Projects: { } chosen })
            {
                if (chosen.Any(project => project is null))
                {
                    throw new InvalidMessageException("the field `projects` holds a null");
                }
                if (chosen.Any(project => project.TestIdentifiers is { } identifiers && identifiers.Any(identifier => identifier is null)))
                {
                    throw new InvalidMessageException("the field `testIdentifiers` holds a null");
                }
            }
            (message as ProjectPropertiesRequest)?.Check();
            (message as ReadDumpRequest)?.Check();
            (message as UseTestCollectorsNotification)?.Check();
            ProjectRequestCheck.Check(message);
            PackageRequestCheck.Check(message);
            return message ?? throw new InvalidMessageException("the field `body` is null");
        }
        catch (JsonException exception)
        {
            throw new InvalidMessageException(exception.Message, exception);
        }
        catch (NotSupportedException exception)
        {
            // The JSON reader refuses an outcome or trigger object without its `kind` this way.
            throw new InvalidMessageException(exception.Message, exception);
        }
    }

    /// <summary>
    /// Returns <paramref name="json"/> with each escaped surrogate pair (<c>\uD834\uDD1E</c>), which the JSON writer
    /// makes of every character outside the Basic Multilingual Plane, written as the character in UTF-8 instead, as the
    /// Rust side writes it. Other escapes are kept.
    /// </summary>
    private static byte[] WithLiteralSurrogatePairs(ReadOnlySpan<byte> json)
    {
        List<byte> written = new(json.Length);
        Span<byte> encoded = stackalloc byte[4];
        int index = 0;
        while (index < json.Length)
        {
            if (json[index] != (byte)'\\' || index + 1 >= json.Length)
            {
                written.Add(json[index]);
                index++;
                continue;
            }
            if (json[index + 1] == (byte)'u'
                && TryReadEscapedUnit(json, index, out char high) && char.IsHighSurrogate(high)
                && TryReadEscapedUnit(json, index + 6, out char low) && char.IsLowSurrogate(low))
            {
                int length = new Rune(high, low).EncodeToUtf8(encoded);
                written.AddRange(encoded[..length]);
                index += 12;
                continue;
            }
            int escapeLength = json[index + 1] == (byte)'u' ? 6 : 2;
            for (int copied = 0; copied < escapeLength && index < json.Length; copied++)
            {
                written.Add(json[index]);
                index++;
            }
        }
        return [.. written];
    }

    // Reads the escape `\uXXXX` at `start` as a UTF-16 code unit.
    private static bool TryReadEscapedUnit(ReadOnlySpan<byte> json, int start, out char unit)
    {
        unit = default;
        if (start + 6 > json.Length || json[start] != (byte)'\\' || json[start + 1] != (byte)'u')
        {
            return false;
        }
        if (!ushort.TryParse(Encoding.ASCII.GetString(json.Slice(start + 2, 4)), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out ushort value))
        {
            return false;
        }
        unit = (char)value;
        return true;
    }

    /// <summary>Returns whether <paramref name="text"/> is one Unicode scalar value, as a Rust <c>char</c> is.</summary>
    private static bool IsOneCharacter(string text) => text.Length switch
    {
        1 => !char.IsSurrogate(text[0]),
        2 => char.IsSurrogatePair(text[0], text[1]),
        _ => false,
    };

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
