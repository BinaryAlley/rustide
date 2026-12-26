using System.Diagnostics;
using System.Text;
using Microsoft.Build.Locator;

namespace Rustide.Host.Evaluation;

/// <summary>
/// Finds the .NET SDK for a folder in a process of its own. When a <c>global.json</c> asks for an SDK that is not installed,
/// the .NET runtime writes the installed ones to the standard output of the process, past <see cref="Console"/> and with no way to turn it
/// off. In the host itself these lines would stand among the messages to the frontend; here they are left out.
/// </summary>
internal static class SdkLocator
{
    /// <summary>The argument with which the host is started as the process that finds the SDK. The folder follows it.</summary>
    public const string Argument = "locate-sdk";

    // Stands before the answer, which no line of the .NET runtime starts with.
    private const string AnswerMark = "rustide-sdk:";

    /// <summary>Is the whole work of the process that finds the SDK: writes the SDK's folder, or nothing when there is none.</summary>
    /// <param name="folder">The folder the SDK is chosen for.</param>
    /// <param name="output">The standard output of the process.</param>
    public static void Answer(string folder, Stream output)
    {
        try
        {
            if (Query(folder)?.MSBuildPath is { } sdkFolder)
            {
                output.Write(Encoding.UTF8.GetBytes($"\n{AnswerMark}{sdkFolder}\n"));
            }
        }
        catch (Exception exception)
        {
            // The locator says this way that there is no SDK. Standard error is that of the host.
            Console.Error.WriteLine($"No .NET SDK could be located for the folder {folder}: {exception.Message}");
        }
    }

    /// <summary>Returns the .NET SDK that the <c>dotnet</c> command would use in <paramref name="folder"/>, or <see langword="null"/> when there is none.</summary>
    /// <param name="folder">The folder the SDK is chosen for.</param>
    public static VisualStudioInstance? Query(string folder) =>
        MSBuildLocator.QueryVisualStudioInstances(new VisualStudioInstanceQueryOptions { DiscoveryTypes = DiscoveryType.DotNetSdk, WorkingDirectory = folder }).FirstOrDefault();

    /// <summary>Starts the process and returns the folder of the SDK for <paramref name="folder"/>, or <see langword="null"/> when there is none.</summary>
    /// <param name="folder">The folder the SDK is chosen for.</param>
    /// <param name="cancellationToken">Ends the process.</param>
    /// <exception cref="OperationCanceledException">Thrown when <paramref name="cancellationToken"/> was cancelled.</exception>
    public static async Task<string?> FindAsync(string folder, CancellationToken cancellationToken)
    {
        string program = Environment.ProcessPath ?? "dotnet";
        ProcessStartInfo start = new(program)
        {
            CreateNoWindow = true,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            StandardOutputEncoding = Encoding.UTF8,
        };
        if (Path.GetFileNameWithoutExtension(program).Equals("dotnet", StringComparison.OrdinalIgnoreCase))
        {
            start.ArgumentList.Add(typeof(SdkLocator).Assembly.Location);
        }
        start.ArgumentList.Add(Argument);
        start.ArgumentList.Add(folder);
        using Process process = Process.Start(start) ?? throw new InvalidOperationException("The process that finds the .NET SDK did not start.");
        try
        {
            string written = await process.StandardOutput.ReadToEndAsync(cancellationToken).ConfigureAwait(false);
            await process.WaitForExitAsync(cancellationToken).ConfigureAwait(false);
            return written.Split('\n').FirstOrDefault(line => line.StartsWith(AnswerMark, StringComparison.Ordinal))?[AnswerMark.Length..].TrimEnd('\r');
        }
        catch (OperationCanceledException)
        {
            process.Kill();
            throw;
        }
    }
}
