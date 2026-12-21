using System.Diagnostics;
using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A restored solution in a new temporary folder for the inheritance margin tests: <c>Models</c> declares contracts
/// and an inheritance tree, and <c>App</c> references it, has a project-level import and shares a file of global
/// usings. Deleted on dispose.
/// </summary>
public sealed class InheritanceSolution : IAsyncLifetime
{
    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Models/Contracts.cs"] = """
            namespace Models;

            public interface IRepository
            {
                void Save();
                int Count { get; }
                event System.EventHandler? Changed;
            }

            public interface IReadRepository : IRepository
            {
                void Read();
            }

            public abstract class Entity<T> : System.IEquatable<Entity<T>>
            {
                public virtual bool Equals(Entity<T>? other) => ReferenceEquals(this, other);
                public override bool Equals(object? obj) => Equals(obj as Entity<T>);
                public override int GetHashCode() => 0;
                public virtual void Touch() { }
                public abstract T Create();
                public virtual int Size { get; set; }
                public virtual event System.EventHandler? Moved;
            }

            public class AggregateRoot<TId> : Entity<TId> where TId : notnull
            {
                public override TId Create() => default!;
            }
            """,
        ["Models/Implementations.cs"] = """
            namespace Models;

            public class Artist : AggregateRoot<int>, IRepository
            {
                public void Save() { }
                public int Count => 0;
                public event System.EventHandler? Changed;
                public override void Touch() { }
                public override bool Equals(object? obj) => base.Equals(obj);
            }

            public sealed class DerivedArtist : Artist
            {
                public override void Touch() { }
            }

            public sealed class Repository : IReadRepository
            {
                public void Save() { }
                public void Read() { }
                public int Count => 0;
                public event System.EventHandler? Changed;
            }

            public static class Helpers
            {
                public static void Help() { }
            }

            public enum Kind
            {
                One,
            }
            """,
        ["App/App.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>net{Environment.Version.Major}.0</TargetFramework>
              </PropertyGroup>
              <ItemGroup>
                <ProjectReference Include="..\Models\Models.csproj" />
                <Using Include="System.Buffers" />
                <Compile Include="..\Shared\GlobalUsings.cs" Link="GlobalUsings.cs" />
              </ItemGroup>
            </Project>
            """,
        ["Shared/GlobalUsings.cs"] = "global using System.Text;\n",
        ["App/Use.cs"] = "namespace App;\n\ninternal class Use;\n",
    });

    private ulong _lastVersion;

    internal LanguageWorkspace Workspace { get; } = new();

    /// <summary>The path of <c>App/Use.cs</c>, a document of the <c>App</c> project.</summary>
    internal string UsePath => _solution.PathOf("App/Use.cs");

    public async ValueTask InitializeAsync()
    {
        Assert.True(MSBuildRegistration.TryRegister(_solution.SolutionFolder, out string? failure), failure);
        EvaluationCompletion completion = await Workspace.OpenSolutionAsync(_solution.SolutionPath, TestContext.Current.CancellationToken);
        Assert.IsType<EvaluationCompletion.Completed>(completion);
    }

    public ValueTask DisposeAsync()
    {
        Workspace.Dispose();
        _solution.Dispose();
        return ValueTask.CompletedTask;
    }

    /// <summary>Returns the absolute path of <paramref name="relativePath"/>, inside the solution folder.</summary>
    internal string PathOf(string relativePath) => _solution.PathOf(relativePath);

    /// <summary>Opens the file at <paramref name="relativePath"/> at a new version with <paramref name="text"/>, and returns the path and version.</summary>
    internal (string Path, ulong Version) Open(string relativePath, string text)
    {
        string path = PathOf(relativePath);
        ulong version = Interlocked.Increment(ref _lastVersion);
        Workspace.OpenDocument(path, version, text);
        return (path, version);
    }

    /// <summary>Opens <paramref name="text"/> as <c>App/Use.cs</c> at a new version and asks for its inheritance margin over all of it.</summary>
    internal Task<InheritanceMarginOutcome> AskAsync(string text, bool includeGlobalImports = true)
    {
        (string path, ulong version) = Open("App/Use.cs", text);
        uint length = (uint)text.Length;
        return Workspace.InheritanceMarginAsync(path, version, 0, length, includeGlobalImports, TestContext.Current.CancellationToken);
    }
}
