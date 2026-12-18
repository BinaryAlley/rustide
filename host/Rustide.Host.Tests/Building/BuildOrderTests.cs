using Rustide.Host.Building;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for <see cref="BuildOrder"/>. Projects are numbers, and each case lists what each of them needs.</summary>
public sealed class BuildOrderTests
{
    [Fact]
    public void TryStart_WhenNeededProjectsHaveNotEnded_ShouldWaitForAllOfThem()
    {
        // Arrange: 2 needs 0 and 1.
        BuildOrder order = new([[], [], [0, 1]]);

        // Act
        int[] atFirst = StartAll(order);
        order.Succeed(0);
        int[] afterOne = StartAll(order);
        order.Succeed(1);
        int[] afterBoth = StartAll(order);

        // Assert
        Assert.Equal([0, 1], atFirst);
        Assert.Empty(afterOne);
        Assert.Equal([2], afterBoth);
    }

    [Fact]
    public void Fail_WhenOthersNeedTheProject_ShouldReturnEachOnceAndNeverStartThem()
    {
        // Arrange: 1 and 2 need 0, 3 needs both, and 4 needs nothing.
        BuildOrder order = new([[], [0], [0], [1, 2], []]);
        StartAll(order);

        // Act
        IReadOnlyList<int> skipped = order.Fail(0);

        // Assert
        Assert.Equal([1, 2, 3], skipped.Order());
        Assert.Empty(StartAll(order));
    }

    [Fact]
    public void TryStart_WhenProjectsNeedEachOther_ShouldStartThemOneAfterTheOther()
    {
        // Arrange: 0, 1 and 2 form a circle, 3 needs itself, and 4 needs the circle.
        BuildOrder order = new([[1], [2], [0], [3], [0]]);

        // Act
        int[] first = StartAll(order);
        IReadOnlyList<int> skipped = order.Fail(0);
        int[] second = StartAll(order);
        order.Fail(1);
        int[] third = StartAll(order);

        // Assert
        Assert.Equal([0, 3], first);
        Assert.Equal([4], skipped);
        Assert.Equal([1], second);
        Assert.Equal([2], third);
        Assert.Equal([true, true, true, true, false], order.IsInCircle);
    }

    [Fact]
    public void Fail_WhenACircleNeedsTheProject_ShouldReturnTheWholeCircle()
    {
        // Arrange: 1 and 2 need each other, and 1 needs 0.
        BuildOrder order = new([[], [0, 2], [1]]);
        StartAll(order);

        // Act
        IReadOnlyList<int> skipped = order.Fail(0);

        // Assert
        Assert.Equal([1, 2], skipped.Order());
        Assert.Empty(StartAll(order));
    }

    [Fact]
    public void WithDependents_WhenAProjectIsAskedAbout_ShouldIncludeWhatNeedsIt()
    {
        // Arrange: 1 needs 0, and 2 needs 1.
        BuildOrder order = new([[], [0], [1], []]);

        // Act
        bool[] reached = order.WithDependents([true, false, false, false]);

        // Assert
        Assert.Equal([true, true, true, false], reached);
    }

    /// <summary>A chain this long would overflow the stack of anything that follows it by recursion.</summary>
    [Fact]
    public void TryStart_WhenAChainIsVeryLong_ShouldStartOneAfterTheOther()
    {
        // Arrange
        const int Count = 100_000;
        BuildOrder order = new([.. Enumerable.Range(0, Count).Select(project => project == Count - 1 ? Array.Empty<int>() : [project + 1])]);

        // Act
        List<int> started = [];
        while (order.TryStart(out int project))
        {
            started.Add(project);
            order.Succeed(project);
        }

        // Assert
        Assert.Equal(Enumerable.Range(0, Count).Reverse(), started);
    }

    [Fact]
    public void TryStart_WhenThereAreNoProjects_ShouldReturnFalse()
    {
        // Act
        bool hasStarted = new BuildOrder([]).TryStart(out _);

        // Assert
        Assert.False(hasStarted);
    }

    private static int[] StartAll(BuildOrder order)
    {
        List<int> started = [];
        while (order.TryStart(out int project))
        {
            started.Add(project);
        }
        return [.. started];
    }
}
