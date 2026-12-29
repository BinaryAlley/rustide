using System.Text.Json.Nodes;
using Microsoft.Diagnostics.NETCore.Client;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>The real host program, started with the argument <c>dump</c> as the frontend starts it for each dump, with the test in the frontend's place.</summary>
internal sealed class DumpProgram() : HostProgram("dump")
{
    /// <summary>Returns the line that carries <paramref name="request"/>.</summary>
    public static string LineOf(ReadDumpRequest request) => LineOf("readDumpRequest", request);

    /// <summary>Returns a request to read <paramref name="dumpPath"/> into new files in <paramref name="folder"/>.</summary>
    public static ReadDumpRequest RequestFor(string dumpPath, string folder, ulong minimumFreeBytes = 0) =>
        new(RequestId, dumpPath, Path.Combine(folder, "heap"), Path.Combine(folder, "contents"), Path.Combine(folder, "layouts"), minimumFreeBytes);

    /// <summary>Makes a dump of the program that runs these tests, with its heap, as the runtime makes it for Rustide.</summary>
    public static void DumpThisProgram(string path) => new DiagnosticsClient(Environment.ProcessId).WriteDump(DumpType.WithHeap, path, logDumpGeneration: false);

    /// <summary>Reads a dump with a new program, from its start to its end.</summary>
    public static async Task<ReadDumpOutcome> ReadAsync(ReadDumpRequest request)
    {
        using DumpProgram program = new();
        await program.ReceiveReadyAsync();
        program.SendLine(LineOf(request));
        ReadDumpOutcome outcome = await program.ReceiveOutcomeAsync();
        (int exitCode, string[] lines) = await program.EndInputAsync();
        Assert.Empty(lines);
        Assert.Equal(0, exitCode);
        return outcome;
    }

    /// <summary>Receives the message with which every host starts.</summary>
    public async Task ReceiveReadyAsync()
    {
        (string type, JsonNode body) = await ReceiveEnvelopeAsync();
        Assert.Equal("hostReadyNotification", type);
        Assert.Equal(new HostReadyNotification(ProtocolVersion.Current), Read<HostReadyNotification>(body));
    }

    /// <summary>Receives until the response, and returns how the request has ended.</summary>
    public async Task<ReadDumpOutcome> ReceiveOutcomeAsync()
    {
        while (true)
        {
            (string type, JsonNode body) = await ReceiveEnvelopeAsync();
            if (type == "readDumpResponse")
            {
                ReadDumpResponse response = Read<ReadDumpResponse>(body);
                Assert.Equal(RequestId, response.RequestId);
                return response.Outcome;
            }
            Assert.Equal("dumpReadProgressNotification", type);
            Assert.Equal(RequestId, Read<DumpReadProgressNotification>(body).RequestId);
        }
    }
}
