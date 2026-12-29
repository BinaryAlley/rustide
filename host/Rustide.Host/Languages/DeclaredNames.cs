using System.Runtime.CompilerServices;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Text;
using Rustide.Host.Protocol;

namespace Rustide.Host.Languages;

/// <summary>Finds the types and members that a C# file declares, by its syntax (GOTOALL-022).</summary>
internal sealed class DeclaredNames
{
    // Longer lists of parameters are cut: nobody can read them in a row.
    private const int MaximumSignatureLength = 200;

    private readonly List<Declaration> _found = [];
    private readonly SourceText _text;
    private readonly CancellationToken _cancellationToken;

    private DeclaredNames(SourceText text, CancellationToken cancellationToken)
    {
        _text = text;
        _cancellationToken = cancellationToken;
    }

    /// <summary>Returns the types and members of <paramref name="root"/>, in the order of the text. Code that is not C# declares nothing.</summary>
    /// <param name="root">The root of the file's syntax tree.</param>
    /// <param name="cancellationToken">Stops it.</param>
    /// <returns>The declarations with a name. What is nested deeper than the thread can follow is left out.</returns>
    public static IReadOnlyList<Declaration> Of(SyntaxNode root, CancellationToken cancellationToken)
    {
        if (root is not CompilationUnitSyntax unit)
        {
            return [];
        }
        DeclaredNames names = new(unit.SyntaxTree.GetText(cancellationToken), cancellationToken);
        names.AddMembers(unit.Members, "");
        return names._found;
    }

    private void AddMembers(SyntaxList<MemberDeclarationSyntax> members, string container)
    {
        if (!RuntimeHelpers.TryEnsureSufficientExecutionStack())
        {
            return;
        }
        foreach (MemberDeclarationSyntax member in members)
        {
            _cancellationToken.ThrowIfCancellationRequested();
            Add(member, container);
        }
    }

    private void Add(MemberDeclarationSyntax member, string container)
    {
        switch (member)
        {
            case BaseNamespaceDeclarationSyntax @namespace:
                AddMembers(@namespace.Members, "");
                break;
            case EnumDeclarationSyntax declared:
                Add(declared.Identifier, "", container, "enum");
                foreach (EnumMemberDeclarationSyntax value in declared.Members)
                {
                    Add(value.Identifier, "", Inside(container, declared.Identifier), "enumMember");
                }
                break;
            case TypeDeclarationSyntax declared:
                AddType(declared, container);
                break;
            case DelegateDeclarationSyntax declared:
                Add(declared.Identifier, Generic(declared.TypeParameterList) + Parameters(declared.ParameterList), container, "delegate");
                break;
            case BaseFieldDeclarationSyntax declared:
                string kind = declared is EventFieldDeclarationSyntax ? "event" : declared.Modifiers.Any(SyntaxKind.ConstKeyword) ? "constant" : "field";
                foreach (VariableDeclaratorSyntax variable in declared.Declaration.Variables)
                {
                    Add(variable.Identifier, "", container, kind);
                }
                break;
            case EventDeclarationSyntax declared:
                Add(declared.Identifier, "", container, "event");
                break;
            case PropertyDeclarationSyntax declared:
                Add(declared.Identifier, "", container, "property");
                break;
            case IndexerDeclarationSyntax declared:
                Add(declared.ThisKeyword, Parameters(declared.ParameterList), container, "property");
                break;
            case MethodDeclarationSyntax declared:
                bool isExtension = declared.ParameterList.Parameters.FirstOrDefault()?.Modifiers.Any(SyntaxKind.ThisKeyword) == true;
                Add(declared.Identifier, Generic(declared.TypeParameterList) + Parameters(declared.ParameterList), container, isExtension ? "extensionMethod" : "method");
                break;
            case ConstructorDeclarationSyntax declared:
                Add(declared.Identifier, Parameters(declared.ParameterList), container, "method");
                break;
            case DestructorDeclarationSyntax declared:
                Add(declared.TildeToken, "~" + declared.Identifier.ValueText, "", container, "method");
                break;
            case OperatorDeclarationSyntax declared:
                Add(declared.OperatorToken, "operator " + declared.OperatorToken.Text, Parameters(declared.ParameterList), container, "method");
                break;
            case ConversionOperatorDeclarationSyntax declared:
                Add(declared.OperatorKeyword, "operator " + OneLine(declared.Type), Parameters(declared.ParameterList), container, "method");
                break;
            default:
                // Statements outside of a type and code that is not complete declare nothing with a name.
                break;
        }
    }

    private void AddType(TypeDeclarationSyntax declared, string container)
    {
        // What stands in an extension block belongs to the type around it, for the block has no name.
        string inside = declared.Identifier.ValueText.Length == 0 ? container : Inside(container, declared.Identifier);
        string kind = declared.Kind() switch
        {
            SyntaxKind.StructDeclaration or SyntaxKind.RecordStructDeclaration => "structure",
            SyntaxKind.InterfaceDeclaration => "interface",
            _ => "class",
        };
        Add(declared.Identifier, Generic(declared.TypeParameterList), container, kind);
        if (declared is RecordDeclarationSyntax { ParameterList: { } parameters })
        {
            // The parameters of a record are its properties.
            foreach (ParameterSyntax parameter in parameters.Parameters)
            {
                Add(parameter.Identifier, "", inside, "property");
            }
        }
        AddMembers(declared.Members, inside);
    }

    private void Add(SyntaxToken identifier, string signature, string container, string icon) => Add(identifier, identifier.ValueText, signature, container, icon);

    private void Add(SyntaxToken place, string name, string signature, string container, string icon)
    {
        // A name that is still missing in the text cannot be looked for.
        if (place.IsMissing || name.Length == 0)
        {
            return;
        }
        int start = place.SpanStart + (place.Text.StartsWith('@') ? 1 : 0);
        LinePosition position = _text.Lines.GetLinePosition(start);
        string shown = signature.Length <= MaximumSignatureLength ? signature : signature[..MaximumSignatureLength] + "\u2026";
        _found.Add(new Declaration(name, shown, container, icon, (uint)position.Line + 1, (uint)position.Character + 1));
    }

    private static string Inside(string container, SyntaxToken identifier) =>
        container.Length == 0 ? identifier.ValueText : $"{container}.{identifier.ValueText}";

    private static string Generic(TypeParameterListSyntax? list) =>
        list is null ? "" : $"<{string.Join(", ", list.Parameters.Select(parameter => parameter.Identifier.ValueText))}>";

    private static string Parameters(BaseParameterListSyntax list)
    {
        string parameters = string.Join(", ", list.Parameters.Select(parameter => parameter.Type is { } type ? OneLine(type) : parameter.Identifier.ValueText));
        return list is BracketedParameterListSyntax ? $"[{parameters}]" : $"({parameters})";
    }

    /// <summary>Returns the code of <paramref name="type"/> without its line breaks and comments.</summary>
    private static string OneLine(TypeSyntax type) => string.Concat(type.WithoutTrivia().NormalizeWhitespace(indentation: "", eol: " ").ToString());
}
