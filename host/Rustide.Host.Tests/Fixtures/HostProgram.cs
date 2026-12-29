using System.Diagnostics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Rustide.Host.Protocol;

namespace Rustide.Host.Tests.Fixtures;

/// <summary>
/// The real host program in one of its modes, started as the frontend starts it, with the test in the frontend's place. Disposing it ends the program and everything it started.
/// </summary>
internal abstract class HostProgram : IDisposable
{
    /// <summary>The request every program of these fixtures is asked first; a program answers once.</summary>
    public const ulong RequestId = 7;

    // Only a guard against a test that never ends; no test asserts how long something takes.
    private static readonly TimeSpan WaitLimit = TimeSpan.FromMinutes(3);

    private static readonly UTF8Encoding Utf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    // The variables the frontend does not pass on either, since they would choose another SDK than the folder does.
    private static readonly string[] VariablesNotInherited =
        ["DOTNET_ROOT", "DOTNET_MULTILEVEL_LOOKUP", "MSBUILD_EXE_PATH", "MSBuildExtensionsPath", "MSBuildSDKsPath", "MSBUILDNOINPROCNODE"];

    private readonly Process _process;
    private readonly StringBuilder _diagnostics = new();

    /// <summary>Starts the program.</summary>
    /// <param name="mode">Its argument, such as <c>build</c>, or <see langword="null"/> for none, which is the mode of the language services.</param>
    /// <param name="variables">The environment variables it gets besides or instead of those of the tests.</param>
    /// <param name="hostFolder">The folder of the program, or <see langword="null"/> for the one that was built with the tests.</param>
    protected HostProgram(string? mode, IReadOnlyDictionary<string, string>? variables = null, string? hostFolder = null)
    {
        ProcessStartInfo start = new(DotnetPath, [Path.Combine(hostFolder ?? AppContext.BaseDirectory, "Rustide.Host.dll"), .. mode is null ? Array.Empty<string>() : [mode]])
        {
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardInputEncoding = Utf8,
            StandardOutputEncoding = Utf8,
            CreateNoWindow = true,
        };
        foreach (string variable in VariablesNotInherited)
        {
            start.Environment.Remove(variable);
        }
        foreach ((string variable, string value) in variables ?? new Dictionary<string, string>())
        {
            start.Environment[variable] = value;
        }
        _process = Process.Start(start)!;
        _process.ErrorDataReceived += (_, line) =>
        {
            lock (_diagnostics)
            {
                _diagnostics.AppendLine(line.Data);
            }
        };
        _process.BeginErrorReadLine();
    }

    /// <summary>The <c>dotnet</c> that runs these tests.</summary>
    public static string DotnetPath => Environment.GetEnvironmentVariable("DOTNET_HOST_PATH") ?? "dotnet";

    /// <summary>What the program wrote to its standard error so far.</summary>
    public string Diagnostics
    {
        get
        {
            lock (_diagnostics)
            {
                return _diagnostics.ToString();
            }
        }
    }

    /// <summary>The priority the program runs at.</summary>
    public ProcessPriorityClass Priority
    {
        get
        {
            _process.Refresh();
            return _process.PriorityClass;
        }
    }

    public void SendCancellation(ulong requestId = RequestId) => SendLine(JsonSerializer.Serialize(new { type = "cancelRequestNotification", body = new { requestId } }));

    /// <summary>Writes <paramref name="line"/> as it is, for what no well-behaved frontend writes.</summary>
    public void SendLine(string line)
    {
        _process.StandardInput.Write(line + "\n");
        _process.StandardInput.Flush();
    }

    /// <summary>Waits until <paramref name="path"/> exists, which something that the program runs writes.</summary>
    public async Task WaitForFileAsync(string path)
    {
        using CancellationTokenSource limit = new(WaitLimit);
        while (!File.Exists(path))
        {
            Assert.False(_process.HasExited, $"the host ended; its diagnostics were: {Diagnostics}");
            await Task.Delay(20, limit.Token);
        }
    }

    public void Dispose()
    {
        if (!_process.HasExited)
        {
            _process.Kill(entireProcessTree: true);
            _process.WaitForExit();
        }
        _process.Dispose();
    }

    /// <summary>Reads a message's body as <typeparamref name="T"/>.</summary>
    protected static T Read<T>(JsonNode body)
        where T : class => Assert.IsType<T>(body.Deserialize(HostOutput.TypeInfoOf<T>()));

    /// <summary>Returns the line that carries <paramref name="body"/> as a message of the type <paramref name="type"/>.</summary>
    protected static string LineOf<T>(string type, T body)
        where T : class => JsonSerializer.Serialize(new { type, body = JsonSerializer.SerializeToNode(body, HostOutput.TypeInfoOf<T>()) });

    /// <summary>Returns the type and the body of the next message of the host; fails when the program ended instead.</summary>
    protected async Task<(string Type, JsonNode Body)> ReceiveEnvelopeAsync()
    {
        string? line = await _process.StandardOutput.ReadLineAsync().WaitAsync(WaitLimit);
        if (line is null)
        {
            // Only then the last of the diagnostics have come too.
            await _process.WaitForExitAsync().WaitAsync(WaitLimit);
        }
        Assert.True(line is not null, $"the host ended; its diagnostics were: {Diagnostics}");
        return HostOutput.ParseEnvelope(line);
    }

    /// <summary>Ends the program's input, as the frontend does after the response, and waits until the program has ended.</summary>
    /// <returns>The program's exit code, and the lines it still wrote to the frontend.</returns>
    protected async Task<(int ExitCode, string[] Lines)> EndInputAsync()
    {
        _process.StandardInput.Close();
        // The rest of the output is read, so that the program never waits for a full pipe.
        string rest = await _process.StandardOutput.ReadToEndAsync().WaitAsync(WaitLimit);
        await _process.WaitForExitAsync().WaitAsync(WaitLimit);
        return (_process.ExitCode, rest.Split('\n', StringSplitOptions.RemoveEmptyEntries));
    }
}
