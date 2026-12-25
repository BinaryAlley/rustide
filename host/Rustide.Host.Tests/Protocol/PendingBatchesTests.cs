using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Protocol;

/// <summary>Tests for <see cref="PendingBatches"/>.</summary>
public sealed class PendingBatchesTests
{
    /// <summary>Covers FINDREF-026.</summary>
    [Fact]
    public void Take_WhenBatchesWereTaken_ShouldMakeRoomForAsMany()
    {
        // Arrange
        PendingBatches batches = new(2);
        batches.Add();
        bool isFullWithOne = batches.IsFull;
        batches.Add();
        bool isFullWithTwo = batches.IsFull;

        // Act
        batches.Take(1);

        // Assert
        Assert.Equal((false, true, false), (isFullWithOne, isFullWithTwo, batches.IsFull));
        batches.Add();
        Assert.True(batches.IsFull);
    }

    /// <summary>Covers FINDREF-026: a frontend that miscounts does not get more than the limit.</summary>
    [Fact]
    public void Take_WhenMoreAreTakenThanWereSent_ShouldNotMakeMoreRoomThanTheLimit()
    {
        // Arrange
        PendingBatches batches = new(1);
        batches.Add();

        // Act
        batches.Take(uint.MaxValue);
        batches.Take(uint.MaxValue);

        // Assert
        Assert.False(batches.IsFull);
        batches.Add();
        Assert.True(batches.IsFull);
    }
}
