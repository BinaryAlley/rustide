using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>Tests for how <see cref="HostSession"/> ends while it finds references (FINDREF-026).</summary>
public sealed class HostSessionReferencesEndTests(FindReferencesSolution solution) : IClassFixture<FindReferencesSolution>
{
    /// <summary>Covers FINDREF-026: a host whose input has ended does not wait for batches to be taken, because nobody can say so any more.</summary>
    [Fact]
    public async Task RunAsync_WhenTheInputEndsWhileTheHostHoldsBack_ShouldEnd()
    {
        // Arrange
        string text = $"class Use\n{{\nint total;\nvoid Go()\n{{\n{string.Concat(Enumerable.Repeat("total++;\n", 2_000))}}}\n}}\n";
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        ReferenceSearch search = await solution.StartAsync(solution.UsePath, version, text.IndexOf("total", StringComparison.Ordinal));
        while (search.BatchCount < 4)
        {
            Assert.True(await solution.ReceiveAsync(search));
        }

        // Act
        Task ending = solution.Host.DisposeAsync().AsTask();

        // Assert
        await ending.WaitAsync(TimeSpan.FromMinutes(1), TestContext.Current.CancellationToken);
    }
}
