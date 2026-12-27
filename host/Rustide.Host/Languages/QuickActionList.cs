using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CodeActions;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>A list of quick actions within the limits of QUICKACT-023, with what is needed to work out what each of them changes (QUICKACT-024).</summary>
internal sealed class QuickActionList
{
    /// <summary>The largest number of actions in a list, children counted.</summary>
    public const int MaximumCount = 200;

    /// <summary>The largest number of levels that the actions of a list are in.</summary>
    private const int MaximumLevelCount = 3;

    // By number. An action with children only opens its submenu and has nothing to work out.
    private readonly List<CodeAction?> _actions = [];
    private readonly Action<string> _log;
    private bool _hasLeftOut;

    /// <summary>Numbers <paramref name="found"/>, and leaves out or cuts what is beyond the limits.</summary>
    /// <param name="found">The actions in the order of the menu.</param>
    /// <param name="solution">The solution that they change.</param>
    /// <param name="log">Takes a line for what is left out or cut.</param>
    public QuickActionList(IReadOnlyList<FoundQuickAction> found, Solution solution, Action<string> log)
    {
        _log = log;
        Solution = solution;
        Actions = Numbered(found, 1);
        if (_hasLeftOut)
        {
            log($"Left out quick actions, because a list has at most {MaximumCount} in {MaximumLevelCount} levels.");
        }
    }

    /// <summary>The solution that the actions change.</summary>
    public Solution Solution { get; }

    /// <summary>The actions as the protocol tells them.</summary>
    public IReadOnlyList<QuickAction> Actions { get; }

    /// <summary>Looks up an action.</summary>
    /// <param name="number">The number of the action.</param>
    /// <param name="action">Roslyn's action, or <see langword="null"/> for one that only opens its submenu.</param>
    /// <returns>Whether the list has the action.</returns>
    public bool TryGet(uint number, out CodeAction? action)
    {
        bool isKnown = number < _actions.Count;
        action = isKnown ? _actions[(int)number] : null;
        return isKnown;
    }

    private IReadOnlyList<QuickAction> Numbered(IReadOnlyList<FoundQuickAction> found, int level)
    {
        List<QuickAction> numbered = [];
        foreach (FoundQuickAction each in found)
        {
            // An action whose submenu would have no room is of no use.
            if (_actions.Count + (each.Children.Count == 0 ? 1 : 2) > MaximumCount || (each.Children.Count > 0 && level == MaximumLevelCount))
            {
                _hasLeftOut = true;
                continue;
            }
            int number = _actions.Count;
            _actions.Add(each.Children.Count == 0 ? each.Action : null);
            IReadOnlyList<QuickAction> children = Numbered(each.Children, level + 1);
            if (each.Children.Count > 0 && children.Count == 0)
            {
                // Everything below it was too deep, so nothing was numbered since.
                _actions.RemoveAt(number);
                continue;
            }
            string title = each.Action.Title;
            if (title.Length > QuickAction.MaximumTitleLength)
            {
                _log($"Cut the title of a quick action, because it has {title.Length} characters.");
            }
            // Fixing everything that is the same comes with a later stage (QUICKACT-021).
            numbered.Add(new QuickAction((uint)number, ShortenedText.Of(title, QuickAction.MaximumTitleLength), each.Group, each.Kind, each.Diagnostic, [], children));
        }
        return numbered;
    }
}
