using System.Text.Json;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>A kind of project that is installed for a user without running <c>dotnet new</c>, for contents that no author would write.</summary>
internal static class InstalledKind
{
    /// <summary>Makes the kind <c>River.Installed</c> in <paramref name="folder"/>.</summary>
    /// <param name="folder">An empty folder.</param>
    /// <param name="symbols">The options of the kind, as JSON.</param>
    /// <returns>A folder of settings that names the kind as <c>dotnet new install</c> does.</returns>
    public static async Task<string> InstallAsync(string folder, string symbols)
    {
        string kind = Path.Combine(folder, "kind");
        string configuration = Directory.CreateDirectory(Path.Combine(kind, ".template.config")).FullName;
        await File.WriteAllTextAsync(Path.Combine(kind, "Water1.csproj"), "<Project />", TestContext.Current.CancellationToken);
        await File.WriteAllTextAsync(Path.Combine(configuration, "template.json"), $$"""
            { "author": "Rustide", "classifications": [ "Water" ], "identity": "River.Installed", "name": "Installed", "shortName": "river-installed",
              "tags": { "language": "C#", "type": "project" }, "sourceName": "Water1", "symbols": {{symbols}} }
            """, TestContext.Current.CancellationToken);
        string settings = Directory.CreateDirectory(Path.Combine(folder, "settings")).FullName;
        string packages = JsonSerializer.Serialize(new { Packages = new[] { new { Details = new { }, InstallerId = Guid.NewGuid(), LastChangeTime = DateTime.UtcNow, MountPointUri = kind } } });
        await File.WriteAllTextAsync(Path.Combine(settings, "packages.json"), packages, TestContext.Current.CancellationToken);
        return settings;
    }
}
