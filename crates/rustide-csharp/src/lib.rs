//! C# language support for the text editor: coloring C# files by their syntax.

mod csharp_classifier;
mod csharp_keywords;
mod csharp_language;
mod csharp_syntax_extension;
mod documentation_markup;
mod links;
mod preprocessor;

pub use csharp_classifier::CSharpClassifier;
pub use csharp_language::register_csharp;
