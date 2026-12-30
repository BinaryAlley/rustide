using System.Text.Json.Nodes;
using Rustide.Host.Evaluation;
using Rustide.Host.Languages;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A <see cref="LanguageWorkspace"/> with a <see cref="SampleSolution"/> whose files use each other's symbols, shared by
/// the tests of one class because restoring and loading a solution takes seconds. Besides <c>Models</c> and <c>App</c> it
/// has <c>Many</c>, a project with two target frameworks, and <c>Shared/Token.cs</c>, a file of both <c>App</c> and
/// <c>Many</c>. The tests that open changed text have symbols of their own, so they change no number of another test.
/// </summary>
public sealed class ReferenceSolution : IAsyncLifetime
{
    private static readonly string TargetFramework = $"net{Environment.Version.Major}.0";

    private readonly SampleSolution _solution = new(new Dictionary<string, string>
    {
        ["Sample.slnx"] = """
            <Solution>
              <Project Path="Models/Models.csproj" />
              <Project Path="App/App.csproj" />
              <Project Path="Many/Many.csproj" />
            </Solution>
            """,
        ["App/App.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFramework>{TargetFramework}</TargetFramework>
              </PropertyGroup>
              <ItemGroup>
                <ProjectReference Include="..\Models\Models.csproj" />
                <Compile Include="..\Shared\Token.cs" />
              </ItemGroup>
            </Project>
            """,
        // The second framework needs nothing that does not come with the SDK, so restoring needs no download.
        ["Many/Many.csproj"] = $"""
            <Project Sdk="Microsoft.NET.Sdk">
              <PropertyGroup>
                <TargetFrameworks>{TargetFramework};{TargetFramework}-windows</TargetFrameworks>
                <EnableWindowsTargeting>true</EnableWindowsTargeting>
                <DisableTransitiveFrameworkReferenceDownloads>true</DisableTransitiveFrameworkReferenceDownloads>
              </PropertyGroup>
              <ItemGroup>
                <Compile Include="..\Shared\Token.cs" />
              </ItemGroup>
            </Project>
            """,
        ["Models/Crate.cs"] = "namespace Models;\n\npublic class Crate\n{\n    public int Weight { get; set; }\n}\n",
        ["Models/Stack.cs"] = "namespace Models;\n\npublic class Stack\n{\n    public Crate Lowest { get; } = new Crate();\n}\n",
        ["App/Loader.cs"] = "using Models;\n\nnamespace App;\n\ninternal class Loader\n{\n    void Load(Crate crate) { crate.Weight = 1; }\n}\n",
        ["App/Scale.cs"] = "using Models;\n\nnamespace App;\n\ninternal class Scale\n{\n    int Read(Stack stack) => stack.Lowest.Weight;\n}\n",
        ["Models/Jar.cs"] = "namespace Models;\n\npublic class Jar;\n",
        ["App/Pantry.cs"] = "using Models;\n\nnamespace App;\n\ninternal class Pantry\n{\n    Jar _first;\n}\n",
        ["Models/Label.cs"] = "namespace Models;\n\npublic class Label\n{\n    public int Number { get; set; }\n}\n",
        ["App/LabelNames.cs"] = "using System.Text.Json.Serialization;\nusing Models;\n\nnamespace App;\n\n[JsonSerializable(typeof(Label))]\ninternal partial class LabelNames : JsonSerializerContext;\n",
        ["Many/Barrel.cs"] = "namespace Many;\n\ninternal class Barrel;\n",
        ["Many/Cellar.cs"] = "namespace Many;\n\ninternal class Cellar\n{\n    Barrel _left;\n    Barrel _right;\n}\n",
        ["Many/Flask.cs"] = "namespace Many;\n\ninternal class Flask;\n",
        ["Many/Rack.cs"] = "namespace Many;\n\ninternal class Rack\n{\n    Flask _only;\n}\n",
        ["Shared/Token.cs"] = "namespace Shared;\n\ninternal class Token;\n\ninternal class Holder\n{\n    Token _held;\n}\n",
        ["Models/Scoop.cs"] = "namespace Models;\n\npublic class Scoop\n{\n    public Scoop(int size) { Size = size; }\n    public int Size { get; }\n    public int Fill() => Size;\n    public int Twice() => Fill() + Fill();\n    public void Rest() { }\n}\n",
        ["App/ScoopChecks.cs"] = "using System;\nusing Models;\n\nnamespace App.Checks;\n\npublic class ScoopChecks<T>\n{\n    [Obsolete]\n    public void Fills() { new Scoop(1).Fill(); new Scoop(2).Fill(); }\n    [Obsolete]\n    public void FillsLater() { Action later = () => new Scoop(1).Fill(); later(); }\n    [Obsolete]\n    public void Doubles() => new Scoop(1).Twice();\n    public void Helps() { new Scoop(1).Fill(); }\n    public class Inner\n    {\n        [Obsolete]\n        public void Fills() { new Scoop(3).Fill(); }\n    }\n}\n",
        ["App/ScoopEdits.cs"] = "using System;\nusing Models;\n\nnamespace App.Checks;\n\npublic class ScoopEdits\n{\n    [Obsolete]\n    public void Changes() { }\n}\n",
        ["App/Turnstile.cs"] = "namespace App;\n\ninternal class Turnstile\n{\n    Shared.Token _last;\n}\n",
    });

    private ulong _lastVersion;

    internal LanguageWorkspace Workspace { get; } = new();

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

    /// <summary>
    /// Opens the file at <paramref name="relativePath"/> at a new version with <paramref name="text"/>, which need not be
    /// what is on disk, and returns the version.
    /// </summary>
    internal ulong Open(string relativePath, string text)
    {
        ulong version = Interlocked.Increment(ref _lastVersion);
        Workspace.OpenDocument(_solution.PathOf(relativePath), version, text);
        return version;
    }

    /// <summary>
    /// Opens the file at <paramref name="relativePath"/> as it is on disk, and counts the uses of
    /// <paramref name="name"/>, which <paramref name="declaration"/> declares there.
    /// </summary>
    internal Task<CountReferencesOutcome> CountAsync(string relativePath, string declaration, string name)
    {
        string path = _solution.PathOf(relativePath);
        string text = File.ReadAllText(path);
        ulong version = Open(relativePath, text);
        uint position = (uint)ClassifiedText.OffsetOf(text, declaration, name);
        return Workspace.CountReferencesAsync(path, version, position, 99, TestContext.Current.CancellationToken);
    }

    /// <summary>
    /// Opens the file at <paramref name="relativePath"/> as it is on disk, and finds the methods of the projects at
    /// <paramref name="projectPaths"/> that use <paramref name="name"/>, which <paramref name="declaration"/> declares there.
    /// </summary>
    internal Task<FindCallersOutcome> FindCallersAsync(string relativePath, string declaration, string name, params string[] projectPaths)
    {
        string path = _solution.PathOf(relativePath);
        string text = File.ReadAllText(path);
        ulong version = Open(relativePath, text);
        uint position = (uint)ClassifiedText.OffsetOf(text, declaration, name);
        return Workspace.FindCallersAsync(path, version, position, [.. projectPaths.Select(_solution.PathOf)], TestContext.Current.CancellationToken);
    }

    /// <summary>Returns the absolute path of the file at <paramref name="relativePath"/>.</summary>
    internal string PathOf(string relativePath) => _solution.PathOf(relativePath);

    /// <summary>
    /// Opens the file at <paramref name="relativePath"/> as it is on disk, and finds the references of <paramref name="name"/>,
    /// which <paramref name="declaration"/> declares there.
    /// </summary>
    internal Task<ReferenceSearch> FindReferencesAsync(string relativePath, string declaration, string name)
    {
        string text = File.ReadAllText(PathOf(relativePath));
        return FindReferencesAsync(relativePath, text, ClassifiedText.OffsetOf(text, declaration, name));
    }

    /// <summary>
    /// Opens the file at <paramref name="relativePath"/> with <paramref name="text"/>, and finds the references of the symbol at
    /// <paramref name="position"/>. Every batch is taken as it comes.
    /// </summary>
    internal async Task<ReferenceSearch> FindReferencesAsync(string relativePath, string text, int position)
    {
        ulong version = Open(relativePath, text);
        HostOutput output = new();
        SymbolReferences? references = null;
        references = new SymbolReferences(version, batch =>
        {
            output.Writer.Write(batch);
            references!.Take(1);
        });
        FindReferencesOutcome outcome =
            await Workspace.FindReferencesAsync(PathOf(relativePath), version, (uint)position, references, TestContext.Current.CancellationToken);
        output.Writer.Write(new FindReferencesResponse(version, outcome));
        ReferenceSearch search = new(version, new Dictionary<string, string> { [PathOf(relativePath)] = text });
        foreach ((string type, JsonNode body) in output.Lines.Select(HostOutput.ParseEnvelope))
        {
            search.Add(type, body);
        }
        return search;
    }
}
