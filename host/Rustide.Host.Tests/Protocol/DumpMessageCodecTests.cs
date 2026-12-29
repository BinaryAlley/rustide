using System.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for the lines of the messages about dumps (MEMPROF-113 in specs/debugger/memory-profiler.md). The Rust side has the same lines in its own tests.</summary>
public sealed class DumpMessageCodecTests
{
    private const string RequestLine =
        """{"type":"readDumpRequest","body":{"requestId":3,"dumpPath":"C:/T/a.dmp","heapPath":"C:/T/heap","contentsPath":"C:/T/contents","layoutsPath":"C:/T/layouts","minimumFreeBytes":1024}}""";

    /// <summary>Covers MEMPROF-113.</summary>
    [Fact]
    public void DecodeMessageToHost_WhenLineIsReadDumpRequest_ShouldReturnTheRequest()
    {
        // Act
        IMessageToHost message = MessageCodec.DecodeMessageToHost(RequestLine);

        // Assert
        Assert.Equal(new ReadDumpRequest(3, "C:/T/a.dmp", "C:/T/heap", "C:/T/contents", "C:/T/layouts", 1024), message);
    }

    /// <summary>Covers MEMPROF-124: a request that is not as the protocol says is no message.</summary>
    [Theory]
    [InlineData("\"requestId\":3", "\"requestId\":3,\"extra\":1")]
    [InlineData("\"minimumFreeBytes\":1024", "\"minimumFreeBytes\":-1")]
    [InlineData("\"dumpPath\":\"C:/T/a.dmp\"", "\"dumpPath\":null")]
    [InlineData("\"dumpPath\":\"C:/T/a.dmp\",", "")]
    public void DecodeMessageToHost_WhenReadDumpRequestIsWrong_ShouldThrow(string from, string to)
    {
        // Arrange
        string line = RequestLine.Replace(from, to, StringComparison.Ordinal);

        // Act and assert
        Assert.NotEqual(RequestLine, line);
        Assert.Throws<InvalidMessageException>(() => MessageCodec.DecodeMessageToHost(line));
    }

    /// <summary>Covers MEMPROF-124: the longest path is taken and a longer one is not.</summary>
    [Theory]
    [InlineData(ReadDumpRequest.MaximumPathLength, true)]
    [InlineData(ReadDumpRequest.MaximumPathLength + 1, false)]
    public void DecodeMessageToHost_WhenAPathIsLong_ShouldGoByTheLimit(int length, bool isTaken)
    {
        // Arrange
        string line = RequestLine.Replace("C:/T/a.dmp", new string('a', length), StringComparison.Ordinal);

        // Act
        Exception? error = Record.Exception(() => MessageCodec.DecodeMessageToHost(line));

        // Assert
        Assert.Equal(isTaken, error is null);
    }

    /// <summary>Covers MEMPROF-104, MEMPROF-113 and MEMPROF-114: what the host answers.</summary>
    [Fact]
    public void EncodeLine_WhenMessageIsAboutADump_ShouldWriteTheWireFormat()
    {
        // Arrange
        (IMessageFromHost Message, string Expected)[] cases =
        [
            (new DumpReadProgressNotification(3, 5), """{"type":"dumpReadProgressNotification","body":{"requestId":3,"objectCount":5}}"""),
            (Answer(new ReadDumpOutcome.Read(8, 1, 2, 3, 4, 5, 6)),
                Line("""{"kind":"read","addressLength":8,"objectCount":1,"referenceCount":2,"heapLength":3,"contentsLength":4,"layoutsLength":5,"missingByteCount":6}""")),
            (Answer(new ReadDumpOutcome.Cancelled()), Line("""{"kind":"cancelled"}""")),
            (Refused(new DumpRefusal.Unreadable()), Line("""{"kind":"refused","reason":{"kind":"unreadable"}}""")),
            (Refused(new DumpRefusal.NoRuntime()), Line("""{"kind":"refused","reason":{"kind":"noRuntime"}}""")),
            (Refused(new DumpRefusal.NoHeap()), Line("""{"kind":"refused","reason":{"kind":"noHeap"}}""")),
            (Refused(new DumpRefusal.MissingRuntimePart("8.0.7")), Line("""{"kind":"refused","reason":{"kind":"missingRuntimePart","runtimeVersion":"8.0.7"}}""")),
            (Refused(new DumpRefusal.OtherComputer("linux arm64")), Line("""{"kind":"refused","reason":{"kind":"otherComputer","system":"linux arm64"}}""")),
            (Refused(new DumpRefusal.TooLarge(DumpLimit.Contents)), Line("""{"kind":"refused","reason":{"kind":"tooLarge","limit":"contents"}}""")),
            (Refused(new DumpRefusal.TooLittleSpace()), Line("""{"kind":"refused","reason":{"kind":"tooLittleSpace"}}""")),
            (Refused(new DumpRefusal.NotWritable()), Line("""{"kind":"refused","reason":{"kind":"notWritable"}}""")),
        ];

        foreach ((IMessageFromHost message, string expected) in cases)
        {
            // Act
            string line = Encoding.UTF8.GetString(MessageCodec.EncodeLine(message));

            // Assert
            Assert.Equal(expected + "\n", line);
        }
    }

    private static ReadDumpResponse Answer(ReadDumpOutcome outcome) => new(3, outcome);

    private static ReadDumpResponse Refused(DumpRefusal reason) => Answer(new ReadDumpOutcome.Refused(reason));

    private static string Line(string outcome) => "{\"type\":\"readDumpResponse\",\"body\":{\"requestId\":3,\"outcome\":" + outcome + "}}";
}
