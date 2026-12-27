using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="QuickActionChangesRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Changes), "changes")]
[JsonDerivedType(typeof(Nothing), "nothing")]
[JsonDerivedType(typeof(NotPossible), "notPossible")]
[JsonDerivedType(typeof(Expired), "expired")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record QuickActionChangesOutcome
{
    private QuickActionChangesOutcome()
    {
    }

    /// <summary>The action changes texts.</summary>
    /// <param name="Files">What changes in each file: at most 10,000 files with 100,000 edits together.</param>
    /// <param name="Warnings">What Roslyn warns of, such as that the code may mean something else afterwards: at most 20.</param>
    /// <param name="NewName">The name that the user may want to choose next, or <see langword="null"/> when there is none.</param>
    public sealed record Changes(IReadOnlyList<FileEdits> Files, IReadOnlyList<string> Warnings, NewNamePlace? NewName) : QuickActionChangesOutcome;

    /// <summary>The code stays as it is.</summary>
    public sealed record Nothing : QuickActionChangesOutcome;

    /// <summary>The action does something that is not supported.</summary>
    /// <param name="Reason">What that is, one of <see cref="QuickActionObstacle"/>.</param>
    public sealed record NotPossible(string Reason) : QuickActionChangesOutcome;

    /// <summary>The list or the action is not known any more, or the solution has changed since the list was made.</summary>
    public sealed record Expired : QuickActionChangesOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : QuickActionChangesOutcome;

    /// <summary>The changes could not be worked out.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : QuickActionChangesOutcome;
}
