using System.Security;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The places that a host for packages uses: a solution with a <c>nuget.config</c> of its own, the folder with the unpacked
/// packages, and the folder of a user who exists only here. What belongs to whoever runs the tests is neither read nor
/// written, and no source counts but those that a test names.
/// </summary>
internal sealed class PackagePlaces : IDisposable
{
    /// <summary>The name of the source that <see cref="PackagePlaces(PackageServer, string)"/> names.</summary>
    public const string SourceName = "Own";

    // Without the second NuGet takes no server without https; a folder can have neither.
    private const string Server = "protocolVersion=\"3\" allowInsecureConnections=\"true\"";

    private readonly string _own = Directory.CreateTempSubdirectory("rustide-package-tests-").FullName;

    /// <summary>Makes the places for a solution without a source.</summary>
    /// <param name="projects">The names of its projects.</param>
    public PackagePlaces(params string[] projects)
    {
        Solution = new BuildSolution([.. projects.Select(project => $"{project}/{project}.csproj")]);
        Directory.CreateDirectory(ProfileFolder);
        Variables = new Dictionary<string, string>(MadeProjectKinds.UserVariables(ProfileFolder))
        {
            ["NUGET_PACKAGES"] = UnpackedFolder,
            ["NUGET_HTTP_CACHE_PATH"] = Path.Combine(_own, "answers"),
            ["NUGET_PLUGINS_CACHE_PATH"] = Path.Combine(_own, "plug-ins"),
            ["NUGET_SCRATCH"] = Path.Combine(_own, "scratch"),
            // NuGet asks a server that failed again, and between two attempts it need not wait here.
            ["NUGET_ENHANCED_NETWORK_RETRY_DELAY_MILLISECONDS"] = "10",
        };
        Configure([]);
    }

    /// <summary>Makes the places for a solution whose only source is <paramref name="server"/>.</summary>
    /// <param name="more">More elements of the configuration file, as XML.</param>
    public PackagePlaces(PackageServer server, string more = "")
        : this()
    {
        Configure([(SourceName, server.Address)], more);
        Secrets.Add(server.Key);
    }

    public BuildSolution Solution { get; }

    /// <summary>The folder of the solution, which the requests name.</summary>
    public string Folder => Solution.Folder;

    /// <summary>Where the packages of this computer lie.</summary>
    public string UnpackedFolder => Path.Combine(_own, "packages");

    /// <summary>The folder of the user as whom the host runs.</summary>
    public string ProfileFolder => Path.Combine(_own, "profile");

    /// <summary>The environment variables that say all this to a host.</summary>
    public Dictionary<string, string> Variables { get; }

    /// <summary>What a host may never write, neither in an answer nor on standard error.</summary>
    public List<string> Secrets { get; } = [];

    /// <summary>Writes the configuration file of the solution.</summary>
    /// <param name="sources">The names of the sources with their addresses or folders.</param>
    /// <param name="more">More elements of the file, as XML.</param>
    public void Configure(IEnumerable<(string Name, string Place)> sources, string more = "")
    {
        IEnumerable<string> entries = sources.Select(source =>
            $"""<add key="{SecurityElement.Escape(source.Name)}" value="{SecurityElement.Escape(source.Place)}" {(source.Place.StartsWith("http", StringComparison.Ordinal) ? Server : "")} />""");
        Solution.WriteFile("nuget.config", $"""
            <configuration>
              <packageSources><clear />{string.Concat(entries)}</packageSources>
              <fallbackPackageFolders><clear /></fallbackPackageFolders>
              {more}
            </configuration>
            """);
    }

    /// <summary>Writes the project <c>name/name.csproj</c>.</summary>
    /// <param name="name">Its name.</param>
    /// <param name="items">Its references, as XML.</param>
    /// <param name="properties">Its properties, as XML, or <see langword="null"/> for the framework of the SDK that runs these tests.</param>
    /// <returns>The project file's absolute path.</returns>
    public string WriteProject(string name, string items, string? properties = null) => Solution.WriteFile($"{name}/{name}.csproj", $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <PropertyGroup>{properties ?? $"<TargetFramework>{BuildSolution.TargetFramework}</TargetFramework>"}</PropertyGroup>
          <ItemGroup>{items}</ItemGroup>
        </Project>
        """);

    /// <summary>Copies the project <paramref name="from"/> with the notes about it, which name the copy instead.</summary>
    /// <returns>The folder of the notes about the copy.</returns>
    public string CopyProject(string from, string to)
    {
        foreach (string path in FolderContents.Files(Solution.PathOf(from)))
        {
            string file = Path.GetRelativePath(Folder, path).Replace(from, to, StringComparison.Ordinal);
            Solution.WriteFile(file, File.ReadAllText(path).Replace(from, to, StringComparison.Ordinal));
        }
        return Solution.PathOf($"{to}/obj");
    }

    /// <summary>Puts <paramref name="packages"/> where a restore unpacks them.</summary>
    public void Unpack(params MadePackage[] packages)
    {
        foreach (MadePackage package in packages)
        {
            package.UnpackTo(UnpackedFolder);
        }
    }

    /// <summary>Writes a file beside the solution, which nothing may ever read.</summary>
    /// <returns>Its absolute path.</returns>
    public string WriteSecretFile(string content)
    {
        string path = Path.Combine(_own, "secret.txt");
        File.WriteAllText(path, content);
        Secrets.Add(content);
        return path;
    }

    /// <summary>Restores the projects of the solution with the host for builds.</summary>
    public async Task<BuildReport> RestoreAsync(params (string Name, string Value)[] variables)
    {
        using BuildProgram program = new([.. Variables.Select(variable => (variable.Key, variable.Value)), .. variables]);
        return await program.BuildAsync(BuildProgram.RequestFor(Solution, RestoreChoice.Only));
    }

    public void Dispose()
    {
        Solution.Dispose();
        Directory.Delete(_own, recursive: true);
    }
}
