namespace Rustide.ConsoleHook;

/// <summary>What Rustide has put into the environment of the program for the hook.</summary>
internal sealed class ConsoleInvitation
{
    private const string HooksVariable = "DOTNET_STARTUP_HOOKS";
    private const string PipeVariable = "RUSTIDE_CONSOLE_PIPE";
    private const string ProcessVariable = "RUSTIDE_CONSOLE_PROCESS";
    private const string SecretVariable = "RUSTIDE_CONSOLE_SECRET";

    private ConsoleInvitation(string pipe, string secret, uint hostProcess)
    {
        Pipe = pipe;
        Secret = secret;
        HostProcess = hostProcess;
    }

    /// <summary>Where Rustide listens.</summary>
    internal string Pipe { get; }

    /// <summary>What proves to Rustide that this is the hook.</summary>
    internal string Secret { get; }

    /// <summary>The number of the process whose console the program joins.</summary>
    internal uint HostProcess { get; }

    /// <summary>
    /// Takes the invitation out of the environment, so that neither the program nor what it starts sees it, or returns null when there is none that can be
    /// followed. The hooks of the user stay: Rustide puts ours before them.
    /// </summary>
    internal static ConsoleInvitation? Take()
    {
        string? pipe = Kernel.ReadVariable(PipeVariable);
        string? secret = Kernel.ReadVariable(SecretVariable);
        uint? hostProcess = NumberOf(Kernel.ReadVariable(ProcessVariable));
        if (pipe is null && secret is null && hostProcess is null)
        {
            return null;
        }
        Kernel.SetEnvironmentVariableW(PipeVariable, null);
        Kernel.SetEnvironmentVariableW(SecretVariable, null);
        Kernel.SetEnvironmentVariableW(ProcessVariable, null);
        Kernel.SetEnvironmentVariableW(HooksVariable, WithoutFirst(Kernel.ReadVariable(HooksVariable)));
        return pipe is null || secret is null || hostProcess is null ? null : new ConsoleInvitation(pipe, secret, hostProcess.Value);
    }

    /// <summary>Returns the startup hooks behind the first one of <paramref name="hooks"/>, or null when there are none.</summary>
    internal static string? WithoutFirst(string? hooks)
    {
        int end = hooks is null ? -1 : hooks.IndexOf(';');
        return end < 0 || end == hooks!.Length - 1 ? null : hooks.Substring(end + 1);
    }

    /// <summary>
    /// Returns the number that <paramref name="text"/> is, or null when it is none. The number parser of .NET would load the user's culture before the program
    /// had a chance to choose one.
    /// </summary>
    internal static uint? NumberOf(string? text)
    {
        if (string.IsNullOrEmpty(text) || text!.Length > 10)
        {
            return null;
        }
        ulong number = 0;
        foreach (char digit in text)
        {
            if (digit < '0' || digit > '9')
            {
                return null;
            }
            number = number * 10 + (ulong)(digit - '0');
        }
        return number > uint.MaxValue ? (uint?)null : (uint)number;
    }
}
