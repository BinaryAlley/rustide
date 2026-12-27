using System.Text.Json.Serialization;

namespace Rustide.Host.Protocol;

/// <summary>How a <see cref="QuickActionsRequest"/> ended. Written as an object whose <c>kind</c> names the case.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Listed), "listed")]
[JsonDerivedType(typeof(Cancelled), "cancelled")]
[JsonDerivedType(typeof(Failed), "failed")]
internal abstract record QuickActionsOutcome
{
    private QuickActionsOutcome()
    {
    }

    /// <summary>The actions are known.</summary>
    /// <param name="List">A number that the host has not used before since it started, by which a <see cref="QuickActionChangesRequest"/> refers to the list.</param>
    /// <param name="Actions">
    /// The actions in the order of the menu, none when nothing is offered: at most 200, children counted, in at most three levels (QUICKACT-023).
    /// </param>
    public sealed record Listed(ulong List, IReadOnlyList<QuickAction> Actions) : QuickActionsOutcome;

    /// <summary>The request was cancelled, or the host does not have the document at the version it asked about.</summary>
    public sealed record Cancelled : QuickActionsOutcome;

    /// <summary>The actions could not be found.</summary>
    /// <param name="Message">Why.</param>
    public sealed record Failed(string Message) : QuickActionsOutcome;
}
