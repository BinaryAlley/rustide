using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program, started with the argument <c>packages</c> as the frontend starts it for the NuGet windows, with the
/// test in the frontend's place. Every line that it writes is searched for the secrets of <see cref="PackagePlaces"/>.
/// Disposing it ends the program and everything it started.
/// </summary>
internal sealed class PackagesProgram : HostProgram
{
    // A host that does not know this mode answers nothing at all. It is asked once for all tests, so that each of them fails at
    // once instead of waiting for its own answer.
    private static readonly Lazy<Task<bool>> AnswersAtAll = new(AskOnceWhetherItAnswersAsync);

    private readonly PackagePlaces _places;
    private readonly HashSet<ulong> _open = [];
    private ulong _lastRequestId = RequestId;

    private PackagesProgram(PackagePlaces places)
        : base("packages", places.Variables)
    {
        _places = places;
    }

    /// <summary>Starts the program and receives the message with which every host starts.</summary>
    public static async Task<PackagesProgram> StartAsync(PackagePlaces places)
    {
        Assert.True(await AnswersAtAll.Value, "Rustide.Host.dll packages does not answer a request about packages (NUGET-045, NUGET-046)");
        return await StartUncheckedAsync(places);
    }

    /// <summary>Asks a new program one thing, from its start to its end, and checks that it ends well and says nothing more.</summary>
    public static async Task<PackageAnswer> AskOnceAsync(PackagePlaces places, PackageRequest request)
    {
        using PackagesProgram program = await StartAsync(places);
        PackageAnswer answer = await program.AskAsync(request);
        await program.EndAsync();
        return answer;
    }

    /// <summary>Sends <paramref name="request"/> with a number of its own.</summary>
    /// <returns>The number.</returns>
    public ulong Send(PackageRequest request)
    {
        ulong requestId = ++_lastRequestId;
        _open.Add(requestId);
        SendLine(LineOf(request, requestId));
        return requestId;
    }

    /// <summary>Sends <paramref name="request"/>, which is no message, because it is past a limit or lacks something; so no answer belongs to it.</summary>
    public void SendWrong(PackageRequest request) => SendLine(LineOf(request, ++_lastRequestId));

    /// <summary>Sends <paramref name="request"/> and receives its answer, which has to be the next.</summary>
    public async Task<PackageAnswer> AskAsync(PackageRequest request)
    {
        ulong requestId = Send(request);
        PackageAnswer answer = await ReceiveAsync();
        Assert.Equal((requestId, $"{request.Kind}Response"), (answer.RequestId, answer.Type));
        return answer;
    }

    /// <summary>Receives the next answer; fails when no request waits for it, so also when one is answered twice.</summary>
    public async Task<PackageAnswer> ReceiveAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        return AnswerOf(type, body);
    }

    /// <summary>Receives the next message, which is either an answer, as <see cref="ReceiveAsync"/> does, or a part of what a change that is tried out says.</summary>
    public async Task<(PackageAnswer? Answer, BuildOutputNotification? Batch)> ReceiveAnyAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        if (type != "buildOutputNotification")
        {
            return (AnswerOf(type, body), null);
        }
        AssertHoldsNoSecret(body.ToJsonString());
        BuildOutputNotification batch = Read<BuildOutputNotification>(body);
        Assert.Contains(batch.RequestId, _open);
        Assert.All(batch.Outputs, output => Assert.Null(output.ProjectNumber));
        Assert.All(batch.Outputs, output => Assert.InRange(output.Text.EnumerateRunes().Count(), 0, PackageMessageLimits.DescriptionLength));
        return (null, batch);
    }

    /// <summary>Tells the host that a batch of output was taken.</summary>
    public void SendTaken(ulong requestId) =>
        SendLine(JsonSerializer.Serialize(new { type = "buildOutputTakenNotification", body = new { requestId, batchCount = 1 } }));

    /// <summary>Asks for a change to be tried out, and receives everything about it.</summary>
    public Task<PackageChangeReport> ChangeAsync(PackageRequest request) => FollowAsync(Send(request));

    /// <summary>Receives until the answer to the change <paramref name="requestId"/>, which has to be the next answer, and takes each batch as soon as it comes.</summary>
    public async Task<PackageChangeReport> FollowAsync(ulong requestId)
    {
        List<BuildOutputNotification> batches = [];
        while (true)
        {
            (PackageAnswer? answer, BuildOutputNotification? batch) = await ReceiveAnyAsync();
            if (answer is not null)
            {
                Assert.Equal((requestId, "preparePackageChangeResponse"), (answer.RequestId, answer.Type));
                return new PackageChangeReport(answer, batches);
            }
            Assert.Equal(requestId, batch!.RequestId);
            batches.Add(batch);
            SendTaken(requestId);
        }
    }

    /// <summary>Ends the program's input and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    public async Task<(int ExitCode, string[] Lines)> CloseAsync()
    {
        (int exitCode, string[] lines) = await EndInputAsync();
        Assert.All(lines, AssertHoldsNoSecret);
        AssertHoldsNoSecret(Diagnostics);
        return (exitCode, lines);
    }

    /// <summary>Ends the program as <see cref="CloseAsync"/> does, and checks that it ends well and says nothing more.</summary>
    public async Task EndAsync()
    {
        (int exitCode, string[] lines) = await CloseAsync();
        Assert.Empty(lines);
        Assert.Equal(0, exitCode);
    }

    private static async Task<PackagesProgram> StartUncheckedAsync(PackagePlaces places)
    {
        PackagesProgram program = new(places);
        try
        {
            (string type, JsonNode body) = await program.ReceiveEnvelopeAsync();
            Assert.Equal("hostReadyNotification", type);
            Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), Read<HostReadyNotification>(body));
            return program;
        }
        catch
        {
            program.Dispose();
            throw;
        }
    }

    private static async Task<bool> AskOnceWhetherItAnswersAsync()
    {
        using PackagePlaces places = new();
        using PackagesProgram program = await StartUncheckedAsync(places);
        program.Send(PackageRequest.Sources());
        try
        {
            await program.ReceiveAsync().WaitAsync(TimeSpan.FromMinutes(1));
            return true;
        }
        catch (TimeoutException)
        {
            return false;
        }
    }

    private PackageAnswer AnswerOf(string type, JsonNode body)
    {
        AssertHoldsNoSecret(body.ToJsonString());
        Assert.Equal(["outcome", "requestId"], body.AsObject().Select(field => field.Key).Order(StringComparer.Ordinal));
        PackageAnswer answer = new(body["requestId"]!.GetValue<ulong>(), type, body["outcome"]!.AsObject());
        Assert.True(_open.Remove(answer.RequestId), $"nobody waits for the answer to request {answer.RequestId}");
        return answer;
    }

    private string LineOf(PackageRequest request, ulong requestId)
    {
        JsonObject body = request.Fields.DeepClone().AsObject();
        body["requestId"] = requestId;
        body.TryAdd("folder", _places.Folder);
        return JsonSerializer.Serialize(new { type = $"{request.Kind}Request", body });
    }

    private void AssertHoldsNoSecret(string text) =>
        Assert.All(_places.Secrets, secret => Assert.DoesNotContain(secret, text, StringComparison.OrdinalIgnoreCase));
}
