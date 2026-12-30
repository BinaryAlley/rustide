using System.Runtime.CompilerServices;
using Rustide.Host.Building;

namespace Rustide.Host.Tests.Building;

/// <summary>Tests for <see cref="StartedPrograms"/>.</summary>
public sealed class StartedProgramsTests
{
    /// <summary>TESTEXP-100: a session that has let go of its programs still writes its last answer. Where that fails, the whole program of the tests ends.</summary>
    [Fact]
    public void Track_WhenNothingAsksForTheProgramsAnyMore_ShouldNotEndThisProcess()
    {
        // Act
        WeakReference programs = TrackAndForget();
        GC.Collect();
        GC.WaitForPendingFinalizers();

        // Assert
        Assert.False(programs.IsAlive);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference TrackAndForget() => new(StartedPrograms.Track());
}
