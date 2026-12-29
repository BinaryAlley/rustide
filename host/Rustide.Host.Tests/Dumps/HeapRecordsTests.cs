using Rustide.Host.Dumps;
using Rustide.Host.Protocol;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Dumps;

/// <summary>Tests for <see cref="HeapRecords"/> and <see cref="NewFile"/> (MEMPROF-113, MEMPROF-124).</summary>
public sealed class HeapRecordsTests
{
    /// <summary>Covers MEMPROF-113: a dump is told in the form of the events of a runtime. The Rust side reads the same bytes in its tests.</summary>
    [Theory]
    [InlineData(8, "12" + "2A000000" + "00000000" + "01000000" + "0000" + "0010000000000000" + "1800000000000000" + "0700000000000000" + "0100000000000000"
        + "13" + "16000000" + "00000000" + "01000000" + "0000" + "0020000000000000" + "00000000")]
    [InlineData(4, "12" + "26000000" + "00000000" + "01000000" + "0000" + "00100000" + "1800000000000000" + "0700000000000000" + "0100000000000000"
        + "13" + "12000000" + "00000000" + "01000000" + "0000" + "00200000" + "00000000")]
    public void Flush_WhenAnObjectWasAdded_ShouldWriteTheFormOfTheEvents(int addressLength, string expected)
    {
        // Arrange
        using DumpFolder folder = new();
        using NewFile file = new(folder.PathOf("heap"), 0);
        HeapRecords records = new(file, addressLength);
        records.AddObject(0x1000, 24, 7, 1);
        records.AddReference(0x2000);

        // Act
        records.Flush();
        file.Finish();

        // Assert
        Assert.Equal(expected, Convert.ToHexString(File.ReadAllBytes(folder.PathOf("heap"))));
        Assert.Equal((ulong)expected.Length / 2, file.Length);
        Assert.Equal((1ul, 1ul), (records.ObjectCount, records.ReferenceCount));
    }

    /// <summary>Covers MEMPROF-124: more types than a snapshot can have end the reading.</summary>
    [Fact]
    public void AddType_WhenThereAreTooMany_ShouldRefuseTheDump()
    {
        // Arrange
        using DumpFolder folder = new();
        using NewFile file = new(folder.PathOf("heap"), 0);
        HeapRecords records = new(file, 8);
        for (ulong type = 0; type < 1_000_000; type++)
        {
            records.AddType(type, 0, "A", TypeTraits.None);
        }

        // Act
        DumpRefusedException error = Assert.Throws<DumpRefusedException>(() => records.AddType(1_000_000, 0, "A", TypeTraits.None));

        // Assert
        Assert.Equal(new DumpRefusal.TooLarge(DumpLimit.Types), error.Refusal);
    }

    /// <summary>Covers MEMPROF-107: a drive with too little space gets no file.</summary>
    [Fact]
    public void NewFile_WhenTheDriveHasTooLittleSpace_ShouldRefuse()
    {
        // Arrange
        using DumpFolder folder = new();

        // Act
        DumpRefusedException error = Assert.Throws<DumpRefusedException>(() => new NewFile(folder.PathOf("heap"), ulong.MaxValue));

        // Assert
        Assert.Equal(new DumpRefusal.TooLittleSpace(), error.Refusal);
        Assert.False(File.Exists(folder.PathOf("heap")));
    }

    /// <summary>Covers MEMPROF-124: a file that is there already stays as it is.</summary>
    [Fact]
    public void NewFile_WhenThereIsAFile_ShouldRefuseAndLeaveIt()
    {
        // Arrange
        using DumpFolder folder = new();
        File.WriteAllText(folder.PathOf("heap"), "mine");

        // Act
        DumpRefusedException error = Assert.Throws<DumpRefusedException>(() => new NewFile(folder.PathOf("heap"), 0));

        // Assert
        Assert.Equal(new DumpRefusal.NotWritable(), error.Refusal);
        Assert.Equal("mine", File.ReadAllText(folder.PathOf("heap")));
    }
}
