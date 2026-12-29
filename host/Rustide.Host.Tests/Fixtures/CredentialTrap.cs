namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// A credential provider of the user, found by its name in a folder of the path
/// (https://learn.microsoft.com/nuget/reference/extensibility/nuget-cross-platform-plugins). It gives no account, but leaves a trace when it is started.
/// </summary>
internal sealed class CredentialTrap
{
    private readonly string _tracePath;

    /// <summary>Puts the provider on the path of every host that is started for <paramref name="places"/> from now on.</summary>
    public CredentialTrap(PackagePlaces places)
    {
        string folder = Directory.CreateDirectory(Path.Combine(places.ProfileFolder, "programs")).FullName;
        _tracePath = Path.Combine(folder, "started.txt");
        if (OperatingSystem.IsWindows())
        {
            File.WriteAllText(Path.Combine(folder, "nuget-plugin-trap.bat"), $"@echo started> \"{_tracePath}\"\r\n");
        }
        else
        {
            string program = Path.Combine(folder, "nuget-plugin-trap");
            File.WriteAllText(program, $"#!/bin/sh\necho started > '{_tracePath}'\n");
            File.SetUnixFileMode(program, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
        }
        places.Variables["PATH"] = folder + Path.PathSeparator + Environment.GetEnvironmentVariable("PATH");
    }

    /// <summary>Whether the provider was started.</summary>
    public bool WasStarted => File.Exists(_tracePath);
}
