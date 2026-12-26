namespace Rustide.Host.Protocol;

/// <summary>
/// With which values of other options a <see cref="ProjectKindOption"/> has an effect: exactly while the values of
/// <paramref name="OptionNames"/> are one of <paramref name="ValueCombinations"/>.
/// </summary>
/// <param name="OptionNames">The names of the other options. <c>Framework</c> is the chosen framework.</param>
/// <param name="ValueCombinations">The combinations, each with one value for each of <paramref name="OptionNames"/>, in their order.</param>
internal sealed record ProjectKindOptionUse(IReadOnlyList<string> OptionNames, IReadOnlyList<IReadOnlyList<string>> ValueCombinations);
