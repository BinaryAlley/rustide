namespace Rustide.Host.Protocol;

/// <summary>A name that a quick action made and that the user may want to choose (QUICKACT-025).</summary>
/// <param name="Path">The absolute path of the file that has the name.</param>
/// <param name="Position">Where the name is, in UTF-16 code units, in the text after the change.</param>
internal sealed record NewNamePlace(string Path, uint Position);
