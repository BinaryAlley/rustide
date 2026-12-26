using System.Diagnostics;
using System.Text;
using Rustide.Host.Projects;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// Kinds of projects that these tests made, installed with <c>dotnet new install</c> for a user who exists only in a
/// temporary folder. The settings of whoever runs the tests are neither read nor written. Shared by the tests of one class,
/// because installing takes a while. The group of each kind is <c>River.</c> and its name here:
/// <list type="bullet">
/// <item><c>Two</c> makes the projects <c>Name</c> and <c>Name.Core</c>, demands the number <c>Depth</c>, and asks for a script, for restoring and for adding to the solution.</item>
/// <item><c>Options</c> has an option of each type, one that depends on another, a hidden one, and one without a name for display.</item>
/// <item><c>Editions</c> has an older edition for net10.0 and a newer one for net11.0; the file <c>edition.txt</c> says which was used.</item>
/// <item><c>Escaping</c> writes beside the folder of the project.</item>
/// <item><c>Text</c> makes no project file.</item>
/// <item><c>Many</c> makes <see cref="ManyFileCount"/> files and has a description that is too long, <c>TooMany</c> makes more files than a plan can hold, and <c>TooLarge</c> few files with too much in them together.</item>
/// <item><c>Broken</c> makes a file with a name that no disk can hold, after others.</item>
/// <item><c>Long</c> has a name that is too long; <c>Elsewhere</c> is only for another operating system; <c>Item</c> is no project.</item>
/// </list>
/// </summary>
public sealed class MadeProjectKinds : IAsyncLifetime
{
    /// <summary>How many files the kind <c>Many</c> makes besides its project file: enough to be cancelled in the middle.</summary>
    internal const int ManyFileCount = 6_000;

    // The folder names of the sources that write the same files again, so that a kind has many files without being large itself.
    private const int CopiedFileCount = 100;

    // The length of the one file that the kind <c>TooLarge</c> writes again and again.
    private const int LargeFileLength = 8 * 1024 * 1024;

    private const string Project ="""<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>""";

    private readonly string _root = Directory.CreateTempSubdirectory("rustide-project-kinds-").FullName;
    private int _workFolderCount;

    /// <summary>The folder in which <c>dotnet new</c> keeps what the made user installed.</summary>
    internal string UserSettingsFolder => Path.Combine(_root, "home", ".templateengine");

    /// <summary>The folder of the user as whom the host runs. It has no settings, and nothing may ever be written to it.</summary>
    internal string ProfileFolder => Path.Combine(_root, "profile");

    /// <summary>The folder that the host may write to.</summary>
    internal string CacheFolder => Path.Combine(_root, "cache");

    /// <summary>
    /// The variables that make <see cref="ProfileFolder"/> the user's folder for the host. The language is not English, since
    /// the host gives English names in every language.
    /// </summary>
    internal IReadOnlyDictionary<string, string> HostVariables => new Dictionary<string, string>(UserVariables(ProfileFolder)) { ["DOTNET_CLI_UI_LANGUAGE"] = "de" };

    public async ValueTask InitializeAsync()
    {
        Directory.CreateDirectory(ProfileFolder);
        Directory.CreateDirectory(Path.Combine(_root, "home"));
        WriteKinds();
        ProcessStartInfo start = new(HostProgram.DotnetPath, ["new", "install", Path.Combine(_root, "kinds")])
        {
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            CreateNoWindow = true,
            WorkingDirectory = _root,
        };
        foreach ((string variable, string value) in UserVariables(Path.Combine(_root, "home")))
        {
            start.Environment[variable] = value;
        }
        using Process process = Process.Start(start)!;
        Task<string> output = process.StandardOutput.ReadToEndAsync();
        string errors = await process.StandardError.ReadToEndAsync();
        await process.WaitForExitAsync();
        Assert.True(process.ExitCode == 0, $"dotnet new install ended with {process.ExitCode}: {await output}{errors}");
        Assert.True(Directory.Exists(UserSettingsFolder), $"dotnet new install wrote no settings: {await output}{errors}");
    }

    public ValueTask DisposeAsync()
    {
        Directory.Delete(_root, recursive: true);
        return ValueTask.CompletedTask;
    }

    /// <summary>Returns the absolute path of a new, empty folder for one test.</summary>
    internal string NewFolder() => Directory.CreateDirectory(Path.Combine(_root, "work", $"{Interlocked.Increment(ref _workFolderCount)}")).FullName;

    /// <summary>Returns a request for the kinds that <paramref name="folder"/> has, those of the made user among them.</summary>
    internal ListProjectKindsRequest ListRequest(string folder) => new(HostProgram.RequestId, folder, CacheFolder, UserSettingsFolder);

    /// <summary>
    /// Returns a request for the project <c>Gate</c> of the made kind <paramref name="kind"/> in the folder <c>Gate</c> of
    /// <paramref name="folder"/>, without a solution.
    /// </summary>
    internal CreateProjectRequest CreateRequest(string kind, string folder, params ChosenProjectOption[] options) => new(
        HostProgram.RequestId, CacheFolder, UserSettingsFolder, $"River.{kind}", "C#", Framework: null, "Gate", Path.Combine(folder, "Gate"), options, Solution: null);

    private static Dictionary<string, string> UserVariables(string folder) => new()
    {
        ["DOTNET_CLI_HOME"] = folder,
        ["HOME"] = folder,
        ["USERPROFILE"] = folder,
        ["APPDATA"] = Path.Combine(folder, "AppData", "Roaming"),
        ["LOCALAPPDATA"] = Path.Combine(folder, "AppData", "Local"),
        ["DOTNET_NOLOGO"] = "true",
        ["DOTNET_CLI_TELEMETRY_OPTOUT"] = "true",
        ["DOTNET_GENERATE_ASPNET_CERTIFICATE"] = "false",
        ["DOTNET_ADD_GLOBAL_TOOLS_TO_PATH"] = "false",
    };

    private void WriteKinds()
    {
        WriteKind("Two", """
            "symbols": {
              "Depth": { "type": "parameter", "datatype": "integer", "defaultValue": "3", "isRequired": true, "displayName": "Depth", "description": "How deep the water is", "replaces": "DEPTH" },
              "Warm": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "displayName": "Warm" }
            },
            "primaryOutputs": [ { "path": "Water1/Water1.csproj" }, { "path": "Water1.Core/Water1.Core.csproj" } ],
            "postActions": [
              { "actionId": "3A7C4B45-1F5D-4A30-959A-51B88E82B5D2", "description": "Writes a file that shows that the script ran", "args": { "executable": "dotnet", "args": "new gitignore" }, "manualInstructions": [ { "text": "Run the script yourself" } ], "continueOnError": true },
              { "actionId": "D396686C-DE0E-4DE6-906D-291CD29FC5DE", "description": "Adds the projects to the solution", "args": { "primaryOutputIndexes": "0;1" }, "manualInstructions": [], "continueOnError": true },
              { "actionId": "210D431B-A78B-4D2F-B762-4ED3E3EA9025", "description": "Restores", "manualInstructions": [], "continueOnError": true }
            ]
            """, ("Water1/Water1.csproj", Project), ("Water1.Core/Water1.Core.csproj", Project), ("Water1.Core/depth.txt", "DEPTH"));
        WriteKind("Options", """
            "symbols": {
              "Container": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "displayName": "_Container", "description": "Whether it runs in one" },
              "System": { "type": "parameter", "datatype": "choice", "defaultValue": "linux", "displayName": "Container _system", "isEnabled": "(Container == true)",
                "choices": [ { "choice": "linux", "displayName": "Linux", "description": "A small one" }, { "choice": "windows" } ] },
              "Title": { "type": "parameter", "datatype": "text", "defaultValue": "water", "displayName": "Title" },
              "Silent": { "type": "parameter", "datatype": "bool", "defaultValue": "false" },
              "Secret": { "type": "parameter", "datatype": "bool", "defaultValue": "false", "displayName": "Secret" }
            }
            """, ("Water1.csproj", Project), (".template.config/dotnetcli.host.json", """{ "symbolInfo": { "Secret": { "isHidden": "true" } } }"""));
        WriteEdition("net10.0", precedence: 100);
        WriteEdition("net11.0", precedence: 200);
        WriteKind("Escaping", """ "sources": [ { "source": "./", "target": "../beside/" } ]""", ("Water1.csproj", Project));
        WriteKind("Text", """ "symbols": {}""", ("notes.txt", "Water1"));
        WriteKind("Many", $"""
            "description": "{new string('d', ProjectMessageLimits.DescriptionLength + 1)}", {Copies(ManyFileCount / CopiedFileCount)}
            """, [("Water1.csproj", Project), .. CopiedFiles()]);
        WriteKind("TooMany", Copies((ProjectMessageLimits.PlannedPathCount / CopiedFileCount) + 1), [("Water1.csproj", Project), .. CopiedFiles()]);
        WriteKind("TooLarge", Copies((int)(ProducedFiles.MaximumContentLength / LargeFileLength) + 1), [("Water1.csproj", Project), ("copied/large.txt", new string('w', LargeFileLength))]);
        WriteKind("Broken", $$"""
            "sources": [ { "modifiers": [ { "rename": { "z-last.txt": "{{new string('z', 300)}}.txt" } } ] } ]
            """, ("Water1.csproj", Project), ("a-first.txt", "a"), ("z-last.txt", "z"));
        WriteKind("Elsewhere", $$"""
            "constraints": { "system": { "type": "os", "args": "{{(OperatingSystem.IsWindows() ? "Linux" : "Windows")}}" } }
            """, ("Water1.csproj", Project));
        WriteKind("Long", """ "symbols": {}""", [("Water1.csproj", Project)], name: new string('n', ProjectMessageLimits.NameLength + 1));
        WriteKind("Item", """ "symbols": {}""", [("Water1.cs", "// Water1")], type: "item");
    }

    private void WriteEdition(string framework, int precedence) => WriteKind("Editions", $$"""
        "precedence": "{{precedence}}",
        "symbols": { "Framework": { "type": "parameter", "datatype": "choice", "defaultValue": "{{framework}}", "displayName": "Framework", "replaces": "FRAMEWORK",
          "choices": [ { "choice": "{{framework}}", "displayName": "For {{framework}}" } ] } }
        """, [("Water1.csproj", Project.Replace("net11.0", "FRAMEWORK", StringComparison.Ordinal)), ("edition.txt", $"edition {precedence}")], identity: $"Editions.{framework}");

    private static IEnumerable<(string Path, string Content)> CopiedFiles() =>
        Enumerable.Range(0, CopiedFileCount).Select(number => ($"copied/file{number}.txt", "water"));

    // The project file once, and the copied files once for each of the folders.
    private static string Copies(int count)
    {
        IEnumerable<string> copies = Enumerable.Range(0, count).Select(number => $$"""{ "source": "copied/", "target": "copy{{number}}/" }""");
        return $$""" "sources": [ { "source": "./", "target": "./", "exclude": [ "copied/**", ".template.config/**" ] }, {{string.Join(", ", copies)}} ]""";
    }

    private void WriteKind(string kind, string more, params (string Path, string Content)[] files) => WriteKind(kind, more, files, identity: null);

    private void WriteKind(string kind, string more, (string Path, string Content)[] files, string? identity = null, string? name = null, string type = "project")
    {
        string configuration = $$"""
            {
              "$schema": "http://json.schemastore.org/template", "author": "Rustide", "classifications": [ "Water", "Test" ],
              "identity": "River.{{identity ?? kind}}", "groupIdentity": "River.{{kind}}", "name": "{{name ?? kind}}", "shortName": "river-{{kind.ToLowerInvariant()}}",
              "tags": { "language": "C#", "type": "{{type}}" }, "sourceName": "Water1", "defaultName": "Water1", "preferNameDirectory": true,
              {{more}}
            }
            """;
        foreach ((string path, string content) in files.Append((".template.config/template.json", configuration)))
        {
            string file = Path.Combine(_root, "kinds", identity ?? kind, path);
            Directory.CreateDirectory(Path.GetDirectoryName(file)!);
            File.WriteAllText(file, content, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        }
    }
}
