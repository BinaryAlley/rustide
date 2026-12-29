using NuGet.Common;
using Rustide.Host.Building;
using Rustide.Host.Protocol;

namespace Rustide.Host.Packages;

/// <summary>Sends what NuGet says while a change is tried out to the frontend, as the output of a build (NUGET-063), and remembers what went wrong.</summary>
/// <param name="sender">Sends the output.</param>
internal sealed class ChangeOutput(BuildMessageSender sender) : LoggerBase(LogLevel.Minimal)
{
    private readonly Lock _lock = new();
    private readonly HashSet<NuGetLogCode> _codes = [];

    /// <summary>Knows what of NuGet's words must not leave the host. Without one, addresses are shortened.</summary>
    public PackageConfiguration? Configuration { get; set; }

    /// <summary>The text of the first error, or <see langword="null"/> when there was none.</summary>
    public string? FirstError { get; private set; }

    /// <summary>Returns whether an error had <paramref name="code"/>.</summary>
    public bool HasError(NuGetLogCode code)
    {
        lock (_lock)
        {
            return _codes.Contains(code);
        }
    }

    /// <summary>Says <paramref name="text"/>, words of ours or of an exception, as an error.</summary>
    public void AddError(string text) => Log(new LogMessage(LogLevel.Error, text));

    /// <inheritdoc/>
    public override void Log(ILogMessage message)
    {
        if (message.Level < LogLevel.Minimal)
        {
            return;
        }
        string text = PlainWords.Limit(Configuration?.Describe(message.Message) ?? PlainWords.ShortenAddresses(message.Message));
        if (message.Level == LogLevel.Minimal)
        {
            sender.Send(new BuildOutput(null, text, null));
            return;
        }
        bool isError = message.Level == LogLevel.Error;
        // Sent within the lock, so that the first error here is the first in the output too.
        lock (_lock)
        {
            if (isError)
            {
                FirstError ??= text;
                _codes.Add(message.Code);
            }
            string? code = message.Code == NuGetLogCode.Undefined ? null : message.Code.ToString();
            string severity = isError ? BuildSeverity.Error : BuildSeverity.Warning;
            BuildDiagnostic diagnostic = new(severity, code, text, null, null, null, null, null, null, null, null);
            sender.Send(new BuildOutput(null, PlainWords.Limit($"{(isError ? "error" : "warning")} {code}: {text}"), diagnostic));
        }
    }

    /// <inheritdoc/>
    public override Task LogAsync(ILogMessage message)
    {
        Log(message);
        return Task.CompletedTask;
    }
}
