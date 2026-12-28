using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="RenameRequest"/> ended (RENAME-029). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Renamed), "renamed")]
[JsonDerivedType(typeof(InvalidName), "invalidName")]
[JsonDerivedType(typeof(NotRenamable), "notRenamable")]
[JsonDerivedType(typeof(TooMany), "tooMany")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record RenameOutcome
{
    private RenameOutcome()
    {
    }

    /// <summary>The edits are known.</summary>
    /// <param name="Files">What changes in each file, each once: at most 10,000 with 100,000 edits together.</param>
    /// <param name="Conflicts">The places whose meaning would change or become unclear: at most 1,000.</param>
    /// <param name="HasMoreConflicts">Whether there are more than <paramref name="Conflicts"/> has.</param>
    public sealed record Renamed(IReadOnlyList<FileEdits> Files, IReadOnlyList<RenameConflict> Conflicts, bool HasMoreConflicts) : RenameOutcome;

    /// <summary>The new name cannot be a name.</summary>
    public sealed record InvalidName : RenameOutcome;

    /// <summary>Nothing at the position can be renamed.</summary>
    /// <param name="Reason">Why, one of <see cref="RenameObstacle"/>.</param>
    /// <param name="Name">The name of the symbol from a library, or <see langword="null"/> where there is no name.</param>
    public sealed record NotRenamable(string Reason, string? Name) : RenameOutcome;

    /// <summary>The rename would change more than 100,000 places or 10,000 files.</summary>
    public sealed record TooMany : RenameOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : RenameOutcome;

    /// <summary>The edits could not be worked out.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : RenameOutcome;
}
