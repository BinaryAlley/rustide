namespace Rustide.Host.Tests.Fixtures;

/// <summary>The numbers of a build's response, so that a test compares them all at once.</summary>
internal sealed record BuildCounts(string Outcome, uint Succeeded, uint Failed, uint UpToDate, uint Skipped, uint Errors, uint Warnings)
{
    public static BuildCounts Of(BuildReport report) => new(
        report.Response.Outcome,
        report.Response.SucceededCount,
        report.Response.FailedCount,
        report.Response.UpToDateCount,
        report.Response.SkippedCount,
        report.Response.ErrorCount,
        report.Response.WarningCount);
}
