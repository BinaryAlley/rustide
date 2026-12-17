;; Rustide's own highlight query for C#, for the syntax pass of specs/editor/syntax-coloring.md. Each capture is
;; named after a classification of `rustide_syntax::Classification`. Where captures overlap, the innermost wins; for
;; the same node, the pattern that comes first wins, so particular patterns come before general ones.

;; Literals (SYNTAX-020, SYNTAX-021). Escapes stay string color until the semantic pass (SYNTAX-022).
[(integer_literal) (real_literal)] @number
(verbatim_string_literal) @string.verbatim
[(string_literal) (raw_string_literal) (character_literal) (escape_sequence) (string_content)] @string
(interpolated_string_expression (interpolation_start) @string)
(interpolated_string_expression "\"" @string)
(interpolated_string_expression (interpolation_quote) @string)
(string_literal_encoding) @keyword

;; Interpolation holes (SYNTAX-023): braces and separators are punctuation, the format specifier is string color.
(interpolation_brace) @punctuation
(interpolation_format_clause) @string
(interpolation_format_clause ":" @punctuation)
(interpolation_alignment_clause "," @punctuation)

;; Comments (SYNTAX-030, SYNTAX-031); the documentation comment's markup is refined in code.
(comment) @comment
(documentation_comment) @comment.documentation

;; While typing (SYNTAX-080, SYNTAX-081): an unclosed string runs to its line's end, an unclosed block comment to the
;; end of the text.
(ERROR "\"" @string)
(ERROR (string_literal_content) @string)
((ERROR "/" @comment . "*") (#set! extends-to-end))

;; Declared names (SYNTAX-050 to SYNTAX-063). Uses of names belong to the semantic pass.
(class_declaration name: (identifier) @type.class)
(record_declaration "struct" name: (identifier) @type.record-struct)
(record_declaration name: (identifier) @type.record)
(struct_declaration name: (identifier) @type.struct)
(interface_declaration name: (identifier) @type.interface)
(enum_declaration name: (identifier) @type.enum)
(delegate_declaration name: (identifier) @type.delegate)
(type_parameter name: (identifier) @type.parameter)
(type_parameter (identifier) @type.parameter)
(namespace_declaration name: (identifier) @namespace)
(file_scoped_namespace_declaration name: (identifier) @namespace)
(method_declaration name: (identifier) @method.extension parameters: (parameter_list . (parameter (modifier) @_this (#eq? @_this "this"))))
(method_declaration name: (identifier) @method)
(local_function_statement name: (identifier) @method)
(parameter name: (identifier) @variable.parameter)
(parameter_list "params" name: (identifier) @variable.parameter)
(local_declaration_statement (modifier "const") (variable_declaration (variable_declarator name: (identifier) @constant)))
(field_declaration (modifier "const") (variable_declaration (variable_declarator name: (identifier) @constant)))
(local_declaration_statement (variable_declaration (variable_declarator name: (identifier) @variable.local)))
(for_statement (variable_declaration (variable_declarator name: (identifier) @variable.local)))
(using_statement (variable_declaration (variable_declarator name: (identifier) @variable.local)))
(fixed_statement (variable_declaration (variable_declarator name: (identifier) @variable.local)))
(foreach_statement left: (identifier) @variable.local)
(catch_declaration name: (identifier) @variable.local)
(field_declaration (variable_declaration (variable_declarator name: (identifier) @field)))
(property_declaration name: (identifier) @property)
(event_field_declaration (variable_declaration (variable_declarator name: (identifier) @event)))
(event_declaration name: (identifier) @event)
(enum_member_declaration name: (identifier) @enum-member)
(labeled_statement . (identifier) @label)
(goto_statement (identifier) @label)
(from_clause name: (identifier) @variable.range)
(let_clause name: (identifier) @variable.range)
(join_clause name: (identifier) @variable.range)
(join_into_clause name: (identifier) @variable.range)
(tuple_element name: (identifier) @tuple-element)

;; Keywords (SYNTAX-010, SYNTAX-011): the particular cases. The general keyword patterns are generated from the
;; keyword lists in `csharp_keywords.rs` and come after every pattern here.
((identifier) @keyword (#eq? @keyword "_"))
((identifier) @keyword (#eq? @keyword "value") (#has-ancestor? @keyword accessor_declaration))
(default_expression "default" @keyword)
(switch_section "default" @keyword.control)
(foreach_statement "in" @keyword.control)
(attribute_target_specifier "return" @keyword)
[(predefined_type) (implicit_type) (modifier) (null_literal) (boolean_literal)] @keyword

;; Operators and punctuation (SYNTAX-015, SYNTAX-016).
(type_argument_list ["<" ">"] @punctuation)
(type_parameter_list ["<" ">"] @punctuation)
(conditional_expression ":" @operator)
[
  "=" "+=" "-=" "*=" "/=" "%=" "&=" "|=" "^=" "<<=" ">>=" ">>>=" "??="
  "+" "-" "*" "/" "%" "++" "--" "!" "~" "&" "|" "^" "<<" ">>" ">>>"
  "&&" "||" "==" "!=" "<" ">" "<=" ">=" "??" "?" "=>" "::" "." "->" ".."
] @operator
[";" "," "(" ")" "[" "]" "{" "}" ":"] @punctuation
