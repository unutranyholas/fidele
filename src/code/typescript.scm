; What the bundled query doesn't tell apart. The later pattern wins.

(type_arguments "<" @variable ">" @variable)
(type_parameters "<" @variable ">" @variable)
(template_substitution "${" @string "}" @string)
(new_expression constructor: (identifier) @type)
(predefined_type) @constant
(nested_type_identifier module: (identifier) @type)

(type_annotation ":" @operator)
(optional_parameter "?" @operator)
(property_signature "?" @operator)
(ternary_expression "?" @operator ":" @operator)
(spread_element "..." @operator)
(rest_pattern "..." @operator)

; Parameters and members of types. A name alone is a match too: ours goes on past the name to come after it.
(formal_parameters (required_parameter pattern: (identifier) @label) ")")
(formal_parameters (optional_parameter pattern: (identifier) @label) ")")
(required_parameter pattern: (rest_pattern (identifier) @label))
(required_parameter pattern: (object_pattern (shorthand_property_identifier_pattern) @label))
(required_parameter pattern: (array_pattern (identifier) @label))
(arrow_function parameter: (identifier) @label)
(property_signature name: (property_identifier) @label)

; Constants, but not those that are functions.
(lexical_declaration kind: "const" (variable_declarator name: (identifier) @constant))
(lexical_declaration kind: "const" (variable_declarator name: (array_pattern (identifier) @constant)))
(lexical_declaration kind: "const" (variable_declarator name: (object_pattern (shorthand_property_identifier_pattern) @constant)))
(for_in_statement kind: "const" left: (identifier) @constant)
(for_in_statement kind: "const" left: (array_pattern (identifier) @constant))
(variable_declarator name: (identifier) @function value: [(function_expression) (arrow_function)])
