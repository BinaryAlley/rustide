//! C# language support for the text editor: coloring C# files by their syntax and, through the language host, by their
//! meaning.

mod answered_files;
mod automatic_formatting;
mod call_answer;
mod csharp_arguments;
mod csharp_classifier;
mod csharp_comments;
mod csharp_expression_reader;
mod csharp_indentation;
mod csharp_keywords;
mod csharp_language;
mod csharp_language_service;
mod csharp_named_value;
mod csharp_navigation;
mod csharp_new_file;
mod csharp_pause_places;
mod csharp_plain_expression;
mod csharp_reference_search;
mod csharp_structure;
mod csharp_syntax_extension;
mod csharp_variable_declarations;
mod diagnostics_answer;
mod documentation_markup;
mod edits_since_searches;
mod embedded_coloring;
mod formatting_answer;
mod links;
mod namespace_declarations;
mod organize_usings_answer;
mod preprocessor;
mod quick_actions_answer;
mod rename_answer;
mod single_request;
mod using_order;

pub use csharp_classifier::CSharpClassifier;
pub use csharp_language::register_csharp;
pub use csharp_language_service::CSharpLanguageService;
