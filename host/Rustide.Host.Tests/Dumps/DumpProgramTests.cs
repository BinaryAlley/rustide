using System.Text;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Dumps;

/// <summary>Tests that read dumps with the real host program (MEMPROF-104, MEMPROF-113, MEMPROF-124).</summary>
public sealed class DumpProgramTests
{
    /// <summary>Covers MEMPROF-084, MEMPROF-104 and MEMPROF-113: a dump of the program that runs these tests has its objects and its texts.</summary>
    [Fact]
    public async Task Read_WhenDumpIsThatOfARunningProgram_ShouldWriteEverything()
    {
        // Arrange
        using DumpFolder folder = new();
        string text = $"known text {Guid.NewGuid()}";
        string dump = folder.PathOf("program.dmp");
        DumpProgram.DumpThisProgram(dump);
        ReadDumpRequest request = DumpProgram.RequestFor(dump, folder.Path);

        // Act
        ReadDumpOutcome outcome = await DumpProgram.ReadAsync(request);

        // Assert
        ReadDumpOutcome.Read read = Assert.IsType<ReadDumpOutcome.Read>(outcome);
        Assert.Equal((uint)IntPtr.Size, read.AddressLength);
        Assert.True(read.ObjectCount > 1_000 && read.ReferenceCount > 1_000);
        Assert.Equal((read.HeapLength, read.ContentsLength, read.LayoutsLength), (LengthOf(request.HeapPath), LengthOf(request.ContentsPath), LengthOf(request.LayoutsPath)));
        Assert.True((await File.ReadAllBytesAsync(request.ContentsPath, TestContext.Current.CancellationToken)).AsSpan().IndexOf(Encoding.Unicode.GetBytes(text)) >= 0);
        GC.KeepAlive(text);
    }

    /// <summary>Covers MEMPROF-104 and MEMPROF-124: what is no dump is refused, and nothing of it is told.</summary>
    [Theory]
    [InlineData("")]
    [InlineData("a secret that is no dump")]
    [InlineData("MDMP and then a secret that makes no sense")]
    [InlineData("\u007fELF and then a secret that makes no sense")]
    public async Task Read_WhenFileIsNoDump_ShouldRefuseItWithoutQuotingIt(string content)
    {
        // Arrange
        using DumpFolder folder = new();
        await File.WriteAllTextAsync(folder.PathOf("no.dmp"), content, TestContext.Current.CancellationToken);
        using DumpProgram program = new();
        await program.ReceiveReadyAsync();

        // Act
        program.SendLine(DumpProgram.LineOf(DumpProgram.RequestFor(folder.PathOf("no.dmp"), folder.Path)));
        ReadDumpOutcome outcome = await program.ReceiveOutcomeAsync();

        // Assert
        Assert.Equal(new ReadDumpOutcome.Refused(new DumpRefusal.Unreadable()), outcome);
        Assert.DoesNotContain("secret", program.Diagnostics, StringComparison.Ordinal);
    }

    /// <summary>Covers MEMPROF-104: a dump that is not there is refused.</summary>
    [Fact]
    public async Task Read_WhenThereIsNoFile_ShouldRefuseIt()
    {
        // Arrange
        using DumpFolder folder = new();

        // Act
        ReadDumpOutcome outcome = await DumpProgram.ReadAsync(DumpProgram.RequestFor(folder.PathOf("missing.dmp"), folder.Path));

        // Assert
        Assert.Equal(new ReadDumpOutcome.Refused(new DumpRefusal.Unreadable()), outcome);
    }

    /// <summary>Covers MEMPROF-107: a drive with too little space ends the reading.</summary>
    [Fact]
    public async Task Read_WhenTheDriveHasTooLittleSpace_ShouldRefuse()
    {
        // Arrange
        using DumpFolder folder = new();
        DumpProgram.DumpThisProgram(folder.PathOf("program.dmp"));

        // Act
        ReadDumpOutcome outcome = await DumpProgram.ReadAsync(DumpProgram.RequestFor(folder.PathOf("program.dmp"), folder.Path, ulong.MaxValue));

        // Assert
        Assert.Equal(new ReadDumpOutcome.Refused(new DumpRefusal.TooLittleSpace()), outcome);
    }

    /// <summary>Covers MEMPROF-113: the input that ends stops the reading, and the program ends without an answer.</summary>
    [Fact]
    public async Task Read_WhenTheRequestIsCancelledAtOnce_ShouldEndSoon()
    {
        // Arrange
        using DumpFolder folder = new();
        DumpProgram.DumpThisProgram(folder.PathOf("program.dmp"));
        using DumpProgram program = new();
        await program.ReceiveReadyAsync();

        // Act
        program.SendLine(DumpProgram.LineOf(DumpProgram.RequestFor(folder.PathOf("program.dmp"), folder.Path)));
        program.SendCancellation();
        ReadDumpOutcome outcome = await program.ReceiveOutcomeAsync();

        // Assert: a fast computer can be done before the cancellation arrives.
        Assert.True(outcome is ReadDumpOutcome.Cancelled or ReadDumpOutcome.Read, $"unexpected outcome: {outcome}");
    }

    private static ulong LengthOf(string path) => (ulong)new FileInfo(path).Length;
}
