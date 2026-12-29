using System.Collections.Immutable;
using System.Text;
using System.Xml;
using System.Xml.Linq;
using Microsoft.CodeAnalysis;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>
/// The documentation comment of a symbol as text for the box about a call's parameters (PARAMINFO-006). Where the comment says that it
/// inherits its text, that is taken from what the symbol overrides or implements.
/// </summary>
internal sealed class DocumentationText
{
    /// <summary>How deep elements of a comment are read, and how far inherited comments are followed. Nobody writes more, but a file can hold it.</summary>
    private const int MaximumDepth = 32;

    private readonly XElement? _comment;
    private readonly Compilation _compilation;

    private DocumentationText(XElement? comment, Compilation compilation)
    {
        _comment = comment;
        _compilation = compilation;
    }

    /// <summary>The text of the summary, empty when there is none.</summary>
    public IReadOnlyList<DescriptionPart> Summary => TextOf(_comment?.Element("summary"));

    /// <summary>Reads the documentation comment of <paramref name="symbol"/>.</summary>
    /// <param name="symbol">The symbol.</param>
    /// <param name="compilation">The compilation in which the comment names other symbols.</param>
    /// <param name="cancellationToken">Cancels the work.</param>
    /// <returns>The text, which is empty when there is no comment or it is not well formed.</returns>
    public static DocumentationText Of(ISymbol symbol, Compilation compilation, CancellationToken cancellationToken)
    {
        ISymbol? documented = symbol is IMethodSymbol { ReducedFrom: { } extension } ? extension : symbol.OriginalDefinition;
        for (int depth = 0; documented is not null && depth < MaximumDepth; depth++)
        {
            XElement? comment = CommentOf(documented, cancellationToken);
            if (comment?.Element("inheritdoc") is null || comment.Element("summary") is not null)
            {
                return new DocumentationText(comment, compilation);
            }
            documented = InheritedFrom(documented)?.OriginalDefinition;
        }
        return new DocumentationText(null, compilation);
    }

    /// <summary>Returns what the comment says about the parameter called <paramref name="name"/>, or nothing.</summary>
    /// <param name="name">The parameter's name.</param>
    /// <param name="isTypeParameter">Whether it is a parameter for a type.</param>
    /// <returns>The text.</returns>
    public IReadOnlyList<DescriptionPart> OfParameter(string name, bool isTypeParameter)
    {
        string element = isTypeParameter ? "typeparam" : "param";
        return TextOf(_comment?.Elements(element).FirstOrDefault(parameter => parameter.Attribute("name")?.Value == name));
    }

    private static XElement? CommentOf(ISymbol symbol, CancellationToken cancellationToken)
    {
        string? xml = symbol.GetDocumentationCommentXml(cancellationToken: cancellationToken);
        if (string.IsNullOrWhiteSpace(xml))
        {
            return null;
        }
        try
        {
            // A comment from a library may have no element around its parts.
            return XElement.Parse($"<comment>{xml}</comment>", LoadOptions.PreserveWhitespace) is var whole && whole.Element("member") is { } member ? member : whole;
        }
        catch (XmlException)
        {
            return null;
        }
    }

    /// <summary>Returns the symbol whose documentation <paramref name="symbol"/> inherits.</summary>
    private static ISymbol? InheritedFrom(ISymbol symbol)
    {
        switch (symbol)
        {
            case IMethodSymbol { OverriddenMethod: { } overridden }:
                return overridden;
            case IPropertySymbol { OverriddenProperty: { } overridden }:
                return overridden;
            case IMethodSymbol { MethodKind: MethodKind.Constructor, ContainingType.BaseType: { } baseType } constructor:
                return baseType.InstanceConstructors.FirstOrDefault(candidate => HaveSameTypes(candidate.Parameters, constructor.Parameters));
            case INamedTypeSymbol type:
                return type.BaseType is { SpecialType: not (SpecialType.System_Object or SpecialType.System_ValueType) } named ? named : type.Interfaces.FirstOrDefault();
            case IMethodSymbol or IPropertySymbol when symbol.ContainingType is { } container:
                return container.AllInterfaces
                    .SelectMany(contract => contract.GetMembers())
                    .FirstOrDefault(member => SymbolEqualityComparer.Default.Equals(container.FindImplementationForInterfaceMember(member), symbol));
            default:
                return null;
        }
    }

    private static bool HaveSameTypes(ImmutableArray<IParameterSymbol> first, ImmutableArray<IParameterSymbol> second) =>
        first.Length == second.Length && first.Zip(second).All(pair => SymbolEqualityComparer.Default.Equals(pair.First.Type, pair.Second.Type));

    private List<DescriptionPart> TextOf(XElement? element)
    {
        Writer writer = new();
        if (element is not null)
        {
            Write(element, writer, 0);
        }
        return writer.Parts;
    }

    private void Write(XElement element, Writer writer, int depth)
    {
        if (depth > MaximumDepth)
        {
            return;
        }
        foreach (XNode node in element.Nodes())
        {
            if (node is XText text)
            {
                writer.Write(text.Value);
            }
            else if (node is XElement inner)
            {
                WriteElement(inner, writer, depth + 1);
            }
        }
    }

    private void WriteElement(XElement element, Writer writer, int depth)
    {
        switch (element.Name.LocalName)
        {
            case "see" or "seealso" when element.Attribute("langword") is { } word:
                writer.Write([new DescriptionPart(word.Value, "keyword")]);
                break;
            case "see" or "seealso" when element.Attribute("cref") is { } reference && !element.Nodes().Any():
                writer.Write(NameOf(reference.Value));
                break;
            case "see" or "seealso" when element.Attribute("href") is { } link && !element.Nodes().Any():
                writer.Write(link.Value);
                break;
            case "paramref" or "typeparamref":
                writer.Write(element.Attribute("name")?.Value ?? string.Empty);
                break;
            case "br":
                writer.BreakLine();
                break;
            case "para" or "item" or "code" or "list":
                writer.BreakLine();
                Write(element, writer, depth);
                writer.BreakLine();
                break;
            case "term" when element.ElementsAfterSelf("description").Any():
                Write(element, writer, depth);
                writer.Write(" \u2013 ");
                break;
            default:
                Write(element, writer, depth);
                break;
        }
    }

    /// <summary>Returns the short name of what <paramref name="reference"/> names, such as <c>T:System.String</c>.</summary>
    private IReadOnlyList<DescriptionPart> NameOf(string reference)
    {
        if (DocumentationCommentId.GetFirstSymbolForDeclarationId(reference, _compilation) is { } symbol)
        {
            return SymbolLabels.PartsOf(symbol.ToDisplayParts(CallDescriptions.NameFormat));
        }
        string name = reference.Length > 1 && reference[1] == ':' ? reference[2..] : reference;
        name = name.Split('(')[0];
        name = name[(name.LastIndexOf('.') + 1)..];
        return [new DescriptionPart(name.Split('`')[0], null)];
    }

    /// <summary>Puts text together with one space where the comment has white space, and without empty lines.</summary>
    private sealed class Writer
    {
        private bool _hasText;
        private bool _isSpaceDue;
        private bool _isLineBreakDue;

        public List<DescriptionPart> Parts { get; } = [];

        public void BreakLine() => _isLineBreakDue = true;

        public void Write(string text)
        {
            StringBuilder words = new();
            foreach (char character in text)
            {
                if (char.IsWhiteSpace(character))
                {
                    _isSpaceDue = true;
                    continue;
                }
                words.Append(Separator()).Append(character);
                // What follows is behind something, also when this is the first text of all.
                _hasText = true;
            }
            if (words.Length > 0)
            {
                Parts.Add(new DescriptionPart(words.ToString(), null));
            }
        }

        public void Write(IReadOnlyList<DescriptionPart> code)
        {
            if (code.Count == 0)
            {
                return;
            }
            if (Separator() is { Length: > 0 } separator)
            {
                Parts.Add(new DescriptionPart(separator, null));
            }
            Parts.AddRange(code);
            _hasText = true;
        }

        /// <summary>Returns what stands between the text so far and what is written next.</summary>
        private string Separator()
        {
            string separator = !_hasText ? string.Empty : _isLineBreakDue ? "\n" : _isSpaceDue ? " " : string.Empty;
            (_isSpaceDue, _isLineBreakDue) = (false, false);
            return separator;
        }
    }
}
