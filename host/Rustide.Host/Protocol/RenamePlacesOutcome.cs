using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="RenamePlacesRequest"/> ended (RENAME-027). Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Found), "found")]
[JsonDerivedType(typeof(NotRenamable), "notRenamable")]
[JsonDerivedType(typeof(TooMany), "tooMany")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record RenamePlacesOutcome
{
    private RenamePlacesOutcome()
    {
    }

    /// <summary>The symbol can be renamed.</summary>
    /// <param name="Name">Its present name, without <c>@</c>.</param>
    /// <param name="Start">Where the name starts at the position asked about, in UTF-16 code units.</param>
    /// <param name="End">Where the name ends there.</param>
    /// <param name="Overloads">What is known about the other methods of the name, one of <see cref="RenameOverloads"/>.</param>
    /// <param name="TypeFile">
    /// How the name of the type compares with that of the file asked about, one of <see cref="RenameTypeFile"/>, or <see langword="null"/> for anything but a type.
    /// </param>
    /// <param name="Files">The files that would change, each once: at most 10,000 with 100,000 places together.</param>
    public sealed record Found(string Name, uint Start, uint End, string Overloads, string? TypeFile, IReadOnlyList<FilePlaces> Files) : RenamePlacesOutcome;

    /// <summary>Nothing at the position can be renamed.</summary>
    /// <param name="Reason">Why, one of <see cref="RenameObstacle"/>.</param>
    /// <param name="Name">The name of the symbol from a library, or <see langword="null"/> where there is no name.</param>
    public sealed record NotRenamable(string Reason, string? Name) : RenamePlacesOutcome;

    /// <summary>The rename would change more than 100,000 places or 10,000 files.</summary>
    public sealed record TooMany : RenamePlacesOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : RenamePlacesOutcome;

    /// <summary>The places could not be found.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : RenamePlacesOutcome;
}
