using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests;

/// <summary>Tests for how <see cref="HostSession"/> ends while it looks for the methods that use a member (REFHINT-034).</summary>
public sealed class HostSessionCallersEndTests(CallersSolution solution) : IClassFixture<CallersSolution>
{
    /// <summary>Covers REFHINT-034: a host whose input ends while it works ends too.</summary>
    [Fact]
    public async Task RunAsync_WhenTheInputEndsWhileMethodsAreLookedFor_ShouldEnd()
    {
        // Arrange
        IEnumerable<string> methods = Enumerable.Range(0, 5_000).Select(index => $"[System.Obsolete] void Runs{index}() {{ Read(); }}\n");
        string text = $"class Use\n{{\nint Read() => 1;\n{string.Concat(methods)}}}\n";
        ulong version = await solution.OpenAsync(solution.UsePath, text);
        await solution.Host.SendAsync(
            CallersSolution.RequestLine(solution.NextNumber(), solution.UsePath, version, text.IndexOf("Read", StringComparison.Ordinal), solution.AppProject));

        // Act
        Task ending = solution.Host.DisposeAsync().AsTask();

        // Assert
        await ending.WaitAsync(TimeSpan.FromMinutes(1), TestContext.Current.CancellationToken);
    }
}
