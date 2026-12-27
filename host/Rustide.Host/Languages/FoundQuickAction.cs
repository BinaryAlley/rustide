using Microsoft.CodeAnalysis.CodeActions;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>A quick action that is offered at a place, before it is numbered (<see cref="QuickActionList"/>).</summary>
/// <param name="Action">Roslyn's action.</param>
/// <param name="Kind">What it is for, one of <see cref="QuickActionKind"/>.</param>
/// <param name="Diagnostic">What it fixes, or <see langword="null"/> for a refactoring.</param>
/// <param name="Group">The number of its group.</param>
/// <param name="Children">The actions of its submenu.</param>
internal sealed record FoundQuickAction(CodeAction Action, string Kind, QuickActionDiagnostic? Diagnostic, uint Group, IReadOnlyList<FoundQuickAction> Children)
{
    /// <summary>The number of actions that this is, its children counted.</summary>
    public int Count { get; } = 1 + Children.Sum(child => child.Count);
}
