namespace Rustide.Host.Protocol;

/// <summary>
/// How much the messages about creating projects can hold (NEWPROJ-088 in specs/shell/new-project.md). A message past one
/// of these limits is no message for either side. Lengths are counted in characters: Unicode code points, not UTF-16 units.
/// </summary>
internal static class ProjectMessageLimits
{
    /// <summary>The choices of an option, and the combinations with which an option has an effect.</summary>
    public const int ChoiceCount = 256;

    /// <summary>The options in a request.</summary>
    public const int ChosenOptionCount = 100;

    /// <summary>The length of a description of a kind, an option, a choice or a step, and of the instructions of a step.</summary>
    public const int DescriptionLength = 2_048;

    /// <summary>The editions of a kind.</summary>
    public const int EditionCount = 32;

    /// <summary>The frameworks of an edition.</summary>
    public const int FrameworkCount = 100;

    /// <summary>The kinds in a list.</summary>
    public const int KindCount = 1_000;

    /// <summary>The labels of a kind, and its short names.</summary>
    public const int LabelCount = 32;

    /// <summary>The steps that were left out.</summary>
    public const int LeftOutStepCount = 100;

    /// <summary>The length of everything that names something, a path excepted.</summary>
    public const int NameLength = 256;

    /// <summary>The options of an edition.</summary>
    public const int OptionCount = 100;

    /// <summary>The length of a path.</summary>
    public const int PathLength = 32_767;

    /// <summary>The files and the folders of a plan together.</summary>
    public const int PlannedPathCount = 10_000;

    /// <summary>The project files in a response.</summary>
    public const int ProjectCount = 1_000;

    /// <summary>The length of the value of an option in a request, of its default, and of the message of a failure.</summary>
    public const int TextLength = 4_096;
}
