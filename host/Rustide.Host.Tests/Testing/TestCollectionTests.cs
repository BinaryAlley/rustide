using System.Xml.Linq;
using Microsoft.VisualStudio.TestPlatform.ObjectModel;
using Rustide.Host.Protocol;
using Rustide.Host.Testing;
using Rustide.Host.Tests.Fixtures;

namespace Rustide.Host.Tests.Testing;

/// <summary>Tests for <see cref="TestCollection"/>: TESTEXP-100 of specs/test/test-explorer.md.</summary>
public sealed class TestCollectionTests
{
    private const string Settings = "<RunSettings><RunConfiguration><ResultsDirectory>results</ResultsDirectory></RunConfiguration></RunSettings>";

    /// <summary>TESTEXP-100: no project file has to name the collector, and a value cannot add settings of its own.</summary>
    [Fact]
    public void Begin_WhenACollectorHasSettings_ShouldNameItAndWriteTheValuesAsText()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollector collector = build.Collector(new TestCollectorSetting("Include", "[Shop]*</Include><Other>1</Other>"));
        TestCollection collection = new([collector], build.Target(), 0);

        // Act
        XElement settings = XElement.Parse(collection.Begin(Settings));

        // Assert
        XElement outside = Assert.Single(settings.Descendants("DataCollector"));
        Assert.Equal("Counter", outside.Attribute("friendlyName")?.Value);
        XElement value = Assert.Single(outside.Element("Configuration")?.Elements() ?? []);
        Assert.Equal("[Shop]*</Include><Other>1</Other>", value.Value);
        XElement inside = Assert.Single(settings.Descendants("InProcDataCollector"));
        Assert.StartsWith("Counting.InProcess, Rustide.Host.Tests,", inside.Attribute("assemblyQualifiedName")?.Value, StringComparison.Ordinal);
        Assert.Equal(Path.GetDirectoryName(collector.AssemblyPath), settings.Element("RunConfiguration")?.Element("TestAdaptersPaths")?.Value);
        Assert.True(File.Exists(Path.Combine(build.KeptFolder, "0", KeptFiles.ListName)));
    }

    [Fact]
    public void Begin_WhenThereAreNoCollectors_ShouldReturnTheSettingsUnchanged()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection collection = new([], build.Target(), 0);

        // Act
        string settings = collection.Begin(Settings);

        // Assert
        Assert.Equal(Settings, settings);
        Assert.Empty(collection.End(1));
    }

    /// <summary>TESTEXP-100: the tests run without a collector that cannot take part, and what is left says why.</summary>
    [Fact]
    public void Begin_WhenTheCollectorCannotTakePart_ShouldLeaveItOutAndSaySo()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection forFramework = new([build.Collector()], build.Target(isForDotNetFramework: true), 0);
        TestCollection withoutFile = new([build.Collector() with { AssemblyPath = Path.Combine(build.BuiltFolder, "missing.dll") }], build.Target(), 1);
        TestCollection withoutProgram = new([build.Collector() with { AssemblyPath = Path.Combine(build.BuiltFolder, "Other.dll") }], build.Target(), 2);

        foreach (TestCollection collection in (TestCollection[])[forFramework, withoutFile, withoutProgram])
        {
            // Act
            string settings = collection.Begin(Settings);

            // Assert
            Assert.Equal(Settings, settings);
            TestsCollectedNotification left = Assert.Single(collection.End(1));
            Assert.Empty(left.FilePaths);
            Assert.Equal(TestOutputSeverity.Error, Assert.Single(left.Messages).Severity);
        }
    }

    /// <summary>TESTEXP-100: what a collector says goes to its feature, whatever case the test platform writes its name in.</summary>
    [Fact]
    public void TakeOutput_WhenTheTextIsOfACollector_ShouldKeepItForTheEnd()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection collection = new([build.Collector()], build.Target(), 0);

        // Act
        bool isOfCollector = collection.TakeOutput(TestOutputSeverity.Warning, "Data collector 'COUNTER' message: no symbols.");
        bool isOfTests = collection.TakeOutput(TestOutputSeverity.Information, "Starting: Shop.Tests");

        // Assert
        Assert.True(isOfCollector);
        Assert.False(isOfTests);
        TestOutput message = Assert.Single(Assert.Single(collection.End(1)).Messages);
        Assert.Equal((TestOutputSeverity.Warning, "Data collector 'COUNTER' message: no symbols."), (message.Severity, message.Text));
    }

    /// <summary>TESTEXP-100: the files outlive the folder of the test platform, and those of others are left alone.</summary>
    [Fact]
    public void TakeFiles_WhenTheCollectorLeftAFile_ShouldMoveItIntoItsFolder()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection collection = new([build.Collector()], build.Target(), 4);
        string left = Path.Combine(build.BuiltFolder, "counts.json");
        File.WriteAllText(left, "{}");
        AttachmentSet ofCollector = new(new Uri("datacollector://counter"), "COUNTER");
        ofCollector.Attachments.Add(new UriDataAttachment(new Uri(left), "counts"));
        AttachmentSet ofOther = new(new Uri("datacollector://other"), "Other");
        ofOther.Attachments.Add(new UriDataAttachment(new Uri(build.AssemblyPath), "another"));

        // Act
        collection.TakeFiles([ofCollector, ofOther]);

        // Assert
        TestsCollectedNotification collected = Assert.Single(collection.End(7));
        Assert.Equal((7UL, "Counter", "net11.0"), (collected.RequestId, collected.CollectorName, collected.TargetFramework));
        string moved = Assert.Single(collected.FilePaths);
        Assert.Equal(build.FilesFolder, Path.GetDirectoryName(moved));
        Assert.True(File.Exists(moved));
        Assert.True(File.Exists(build.AssemblyPath));
    }

    /// <summary>TESTEXP-100: what a collector did not put back is put back before the end is told.</summary>
    [Fact]
    public void End_WhenTheCollectorLeftAnAssemblyChanged_ShouldPutItBack()
    {
        // Arrange
        using CollectedBuild build = new();
        TestCollection collection = new([build.Collector()], build.Target(), 0);
        collection.Begin(Settings);
        build.ChangeAssembly();

        // Act
        TestsCollectedNotification left = Assert.Single(collection.End(1));

        // Assert
        Assert.Empty(left.Messages);
        Assert.Equal(CollectedBuild.Original, File.ReadAllBytes(build.AssemblyPath));
    }
}
