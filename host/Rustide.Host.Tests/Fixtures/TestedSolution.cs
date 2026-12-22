namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A built solution with test projects, shared by the tests of one class because building it takes a while. The test
/// projects reference the same packages, in the same versions, as the project of these tests itself, so they are on the
/// machine already and restoring them needs no download.
/// <list type="bullet">
/// <item><c>Shop.Tests</c> has five tests: one passes, one writes a line and fails, one is skipped, and one runs twice with a trait.</item>
/// <item><c>Shop.Crash</c> has one test, which ends its test program.</item>
/// <item><c>Shop.Slow</c> has one test, which writes <see cref="SlowTestIdPath"/> and then never ends.</item>
/// <item><c>Shop.Newer</c> says that it runs its tests itself, and has no test that the test platform finds.</item>
/// <item><c>Shop.Later</c> says that it holds tests, and its built files are gone.</item>
/// </list>
/// </summary>
public sealed class TestedSolution : IAsyncLifetime
{
    private const string Packages = """
        <PackageReference Include="Microsoft.NET.Test.Sdk" Version="18.13.0" />
        <PackageReference Include="xunit.v3" Version="3.2.2" />
        <PackageReference Include="xunit.runner.visualstudio" Version="3.1.5" />
        """;

    private const string ShopTests = """
        using Xunit;

        namespace Shop.Tests;

        public class CartTests(ITestOutputHelper output)
        {
            [Fact]
            public void Adds_the_price() => Assert.Equal(4, Shop.Core.Prices.Sum(2, 2));

            [Fact]
            public void Fails()
            {
                output.WriteLine("about to fail");
                Assert.Equal(5, Shop.Core.Prices.Sum(2, 2));
            }

            [Fact(Skip = "not today")]
            public void Is_skipped()
            {
            }

            [Theory]
            [InlineData(1)]
            [InlineData(2)]
            [Trait("Kind", "Fast")]
            public void Takes(int count) => Assert.True(count > 0);
        }
        """;

    private readonly BuildSolution _solution = new(
        "Shop.Core/Shop.Core.csproj", "Shop.Tests/Shop.Tests.csproj", "Shop.Crash/Shop.Crash.csproj", "Shop.Slow/Shop.Slow.csproj", "Shop.Newer/Shop.Newer.csproj", "Shop.Later/Shop.Later.csproj");

    internal string SolutionPath => _solution.SolutionPath;

    /// <summary>The source file of <c>Shop.Tests</c>.</summary>
    internal string TestsCodePath => _solution.PathOf("Shop.Tests/Code.cs");

    /// <summary>The file that the test of <c>Shop.Slow</c> writes the id of its process to, once it runs.</summary>
    internal string SlowTestIdPath => _solution.PathOf("slow-test-id");

    /// <summary>Returns the absolute path of the project file of the project called <paramref name="name"/>.</summary>
    internal string ProjectPath(string name) => _solution.PathOf($"{name}/{name}.csproj");

    public async ValueTask InitializeAsync()
    {
        _solution.WriteLibrary("Shop.Core", "namespace Shop.Core; public static class Prices { public static int Sum(int first, int second) => first + second; }");
        WriteTestProject("Shop.Tests", ShopTests, """<ProjectReference Include="..\Shop.Core\Shop.Core.csproj" />""");
        WriteTestProject("Shop.Crash", """
            using Xunit;

            namespace Shop.Crash;

            public class CrashTests
            {
                [Fact]
                public void Ends_the_program() => System.Environment.Exit(3);
            }
            """);
        // The id file gets its name only once it is complete, so that whoever waits for it never reads half of it.
        WriteTestProject("Shop.Slow", $$"""
            using Xunit;

            namespace Shop.Slow;

            public class SlowTests
            {
                [Fact]
                public void Never_ends()
                {
                    const string IdPath = @"{{SlowTestIdPath}}";
                    System.IO.File.WriteAllText(IdPath + ".new", System.Environment.ProcessId.ToString());
                    System.IO.File.Move(IdPath + ".new", IdPath);
                    System.Threading.Thread.Sleep(System.Threading.Timeout.Infinite);
                }
            }
            """);
        _solution.WriteLibrary("Shop.Newer", "public class Nothing;", properties: "<IsTestProject>true</IsTestProject><IsTestingPlatformApplication>true</IsTestingPlatformApplication>");
        _solution.WriteLibrary("Shop.Later", "public class Nothing;", properties: "<IsTestProject>true</IsTestProject>");
        BuildReport report = await BuildProgram.BuildAsync(_solution);
        Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
        Directory.Delete(_solution.PathOf("Shop.Later/bin"), recursive: true);
    }

    public ValueTask DisposeAsync()
    {
        // Fails while a program keeps a file of the solution open, which none may after its request was answered.
        _solution.Dispose();
        return ValueTask.CompletedTask;
    }

    private void WriteTestProject(string name, string code, string references = "")
    {
        _solution.WriteFile($"{name}/Code.cs", code);
        _solution.WriteFile($"{name}/{name}.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework><OutputType>Exe</OutputType></PropertyGroup>
              <ItemGroup>{Packages}{references}</ItemGroup>
            </Project>
            """);
    }
}
