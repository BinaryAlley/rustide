using System.Reflection;
using System.Xml.Linq;
using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;

namespace Rustide.Host.Testing;

/// <summary>
/// What collectors add to the run of one test target, and what they leave (TESTEXP-100). <see cref="Begin"/> comes before
/// the run, <see cref="TakeOutput"/> and <see cref="TakeFiles"/> during it, and <see cref="End"/> after it. A collector
/// that cannot take part is left out and the tests run without it.
/// </summary>
/// <param name="collectors">The collectors of the run.</param>
/// <param name="target">What the tests are of.</param>
/// <param name="number">The number of the target within the run, which tells its folders from those of the others.</param>
internal sealed class TestCollection(IReadOnlyList<TestCollector> collectors, TestTarget target, int number)
{
    /// <summary>The largest number of texts of one collector that are passed on for one target.</summary>
    private const int MaximumMessageCount = 1_000;

    private readonly Lock _stateLock = new();
    private readonly List<Participant> _participants = [.. collectors.Select(collector => new Participant(collector))];

    /// <summary>Keeps the originals of what the collectors change, and returns the settings for a run with them.</summary>
    /// <param name="settings">The settings of a run without collectors.</param>
    /// <returns>The settings with those collectors that can take part.</returns>
    public string Begin(string settings)
    {
        XElement root = XElement.Parse(settings);
        XElement outside = new("DataCollectors");
        XElement inside = new("InProcDataCollectors");
        List<string> folders = [];
        foreach (Participant participant in _participants)
        {
            TestCollector collector = participant.Collector;
            string? assembly = target.IsForDotNetFramework ? collector.DotnetFrameworkAssemblyPath : collector.AssemblyPath;
            if (assembly is null || !File.Exists(assembly))
            {
                string reason = assembly is null ? "it cannot take part in tests of the .NET Framework" : $"there is no file {assembly}";
                participant.Messages.Add(new TestOutput(TestOutputSeverity.Error, $"The tests of {Name} ran without the collector, because {reason}."));
                continue;
            }
            try
            {
                string typeName = $"{collector.InProcessTypeName}, {AssemblyName.GetAssemblyName(assembly).FullName}";
                participant.Kept = KeptFiles.Keep(Path.GetDirectoryName(target.AssemblyPath) ?? "", collector.KeptAssemblyNames, Path.Combine(collector.KeptFolder, $"{number}"));
                inside.Add(new XElement("InProcDataCollector", new XAttribute("friendlyName", collector.Name), new XAttribute("enabled", "True"),
                    new XAttribute("assemblyQualifiedName", typeName), new XAttribute("codebase", assembly)));
            }
            catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or BadImageFormatException)
            {
                // Without the originals nothing may be changed.
                participant.Messages.Add(new TestOutput(TestOutputSeverity.Error, $"The tests of {Name} ran without the collector: {exception.Message}"));
                continue;
            }
            outside.Add(new XElement("DataCollector", new XAttribute("friendlyName", collector.Name), new XAttribute("enabled", "True"),
                new XElement("Configuration", collector.Settings.Select(setting => new XElement(setting.Name, setting.Value)))));
            folders.Add(Path.GetDirectoryName(assembly) ?? "");
        }
        if (folders.Count == 0)
        {
            return settings;
        }
        root.Element("RunConfiguration")?.Add(new XElement("TestAdaptersPaths", string.Join(';', folders.Distinct(StringComparer.Ordinal))));
        root.Add(new XElement("DataCollectionRunSettings", outside), new XElement("InProcDataCollectionRunSettings", inside));
        return root.ToString(SaveOptions.DisableFormatting);
    }

    /// <summary>Takes a text of the test platform when it is one of a collector's.</summary>
    /// <param name="severity">One of <see cref="TestOutputSeverity"/>.</param>
    /// <param name="text">The text.</param>
    /// <returns>Whether it is one, so that it does not belong to the output of the tests.</returns>
    public bool TakeOutput(string severity, string text)
    {
        lock (_stateLock)
        {
            // The test platform does not distinguish upper and lower case in these names, and passes on what a collector says with the name of it in quotes before the text.
            Participant? speaking = _participants.Find(participant => text.Contains($"'{participant.Collector.Name}'", StringComparison.OrdinalIgnoreCase));
            if (speaking is { Messages.Count: < MaximumMessageCount })
            {
                speaking.Messages.Add(new TestOutput(severity, text));
            }
            return speaking is not null;
        }
    }

    /// <summary>Moves the files that collectors left into their folders.</summary>
    /// <param name="attachments">What the test platform says was left.</param>
    public void TakeFiles(IEnumerable<AttachmentSet> attachments)
    {
        lock (_stateLock)
        {
            foreach (AttachmentSet left in attachments)
            {
                if (_participants.Find(participant => string.Equals(participant.Collector.Name, left.DisplayName, StringComparison.OrdinalIgnoreCase)) is not { } participant)
                {
                    continue;
                }
                foreach (string source in left.Attachments.Select(attachment => attachment.Uri).Where(uri => uri.IsFile).Select(uri => uri.LocalPath))
                {
                    try
                    {
                        Directory.CreateDirectory(participant.Collector.FilesFolder);
                        string destination = Path.Combine(participant.Collector.FilesFolder, $"{number}-{participant.Files.Count}-{Path.GetFileName(source)}");
                        File.Move(source, destination, overwrite: true);
                        participant.Files.Add(destination);
                    }
                    catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
                    {
                        participant.Messages.Add(new TestOutput(TestOutputSeverity.Error, $"A file that the collector left could not be moved: {exception.Message}"));
                    }
                }
            }
        }
    }

    /// <summary>Puts back what the collectors changed and did not put back themselves.</summary>
    /// <param name="requestId">The request that the run belongs to.</param>
    /// <returns>What each of them left.</returns>
    public IReadOnlyList<TestsCollectedNotification> End(ulong requestId)
    {
        lock (_stateLock)
        {
            foreach (Participant participant in _participants)
            {
                if (participant.Kept?.PutBack() is { } sentences)
                {
                    participant.Messages.Add(new TestOutput(TestOutputSeverity.Warning, $"Not all built files of {Name} are as they were before the run. {sentences}"));
                }
            }
            return
            [
                .. _participants.Select(participant => new TestsCollectedNotification(
                    requestId, participant.Collector.Name, target.ProjectPath, target.TargetFramework, [.. participant.Files], [.. participant.Messages])),
            ];
        }
    }

    private string Name => $"{target.ProjectPath} ({target.TargetFramework})";

    private sealed class Participant(TestCollector collector)
    {
        public TestCollector Collector { get; } = collector;

        public KeptFiles? Kept { get; set; }

        public List<string> Files { get; } = [];

        public List<TestOutput> Messages { get; } = [];
    }
}
