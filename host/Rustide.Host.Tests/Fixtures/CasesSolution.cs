namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A built solution with one test project, <c>Shop.Cases</c>, shared by the tests of one class because building it takes
/// a while. Its one test method has three cases that are known only while it runs, since their arguments cannot be
/// written down beforehand: the first passes, the second fails with <see cref="Failure"/> and the third passes. The
/// project references the same packages, in the same versions, as the project of these tests itself, so they are on the
/// machine already and restoring them needs no download.
/// </summary>
public sealed class CasesSolution : IAsyncLifetime
{
    /// <summary>What the case that fails says.</summary>
    internal const string Failure = "the second case fails";

    private readonly BuildSolution _solution = new("Shop.Cases/Shop.Cases.csproj");

    internal string SolutionPath => _solution.SolutionPath;

    /// <summary>The project file of <c>Shop.Cases</c>.</summary>
    internal string ProjectPath => _solution.PathOf("Shop.Cases/Shop.Cases.csproj");

    public async ValueTask InitializeAsync()
    {
        _solution.WriteFile("Shop.Cases/Code.cs", $$"""
            using System.Collections.Generic;
            using Xunit;

            namespace Shop.Cases;

            public sealed class Amount(int value)
            {
                public int Value => value;
            }

            public class CaseTests
            {
                public static IEnumerable<object[]> Amounts() => [[new Amount(1)], [new Amount(2)], [new Amount(3)]];

                [Theory]
                [MemberData(nameof(Amounts))]
                public void Checks(Amount amount) => Assert.True(amount.Value != 2, "{{Failure}}");
            }
            """);
        _solution.WriteFile("Shop.Cases/Shop.Cases.csproj", $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup><TargetFramework>{BuildSolution.TargetFramework}</TargetFramework><OutputType>Exe</OutputType></PropertyGroup>
              <ItemGroup>
                <PackageReference Include="Microsoft.NET.Test.Sdk" Version="18.13.0" />
                <PackageReference Include="xunit.v3" Version="3.2.2" />
                <PackageReference Include="xunit.runner.visualstudio" Version="3.1.5" />
              </ItemGroup>
            </Project>
            """);
        BuildReport report = await BuildProgram.BuildAsync(_solution);
        Assert.True(report.Response.Outcome == "succeeded", string.Join('\n', report.Outputs.Select(output => output.Text)));
    }

    public ValueTask DisposeAsync()
    {
        // Fails while a program keeps a file of the solution open, which none may after its request was answered.
        _solution.Dispose();
        return ValueTask.CompletedTask;
    }
}
