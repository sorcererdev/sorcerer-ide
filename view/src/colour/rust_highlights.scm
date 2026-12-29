; What the Rust grammar's own highlight query leaves out. This is read after it, and where two rules
; match the same piece of code the later one wins.

; Keywords that say where the program goes next. The `for` of `impl Clock for FixedClock` is not one.
[
  "await"
  "break"
  "continue"
  "else"
  "if"
  "loop"
  "match"
  "return"
  "while"
  "yield"
] @keyword.control
(for_expression ["for" "in"] @keyword.control)

; A function where it is defined. One still being typed does not parse yet, and its parts are in an
; `ERROR`: the third rule keeps its name coloured meanwhile.
(function_item name: (identifier) @function.definition)
(function_signature_item name: (identifier) @function.definition)
(ERROR "fn" . (identifier) @function.definition)

; A type where it is defined, and one still being typed.
(struct_item name: (type_identifier) @type.definition)
(enum_item name: (type_identifier) @type.definition)
(union_item name: (type_identifier) @type.definition)
(trait_item name: (type_identifier) @type.definition)
(type_item name: (type_identifier) @type.definition)
(associated_type name: (type_identifier) @type.definition)
(ERROR ["struct" "enum" "union" "trait"] . (type_identifier) @type.definition)

; Within a macro there is no syntax, only words and brackets: a small word before a `(` is a call.
((token_tree (identifier) @function . (token_tree "("))
 (#match? @function "^[a-z_]"))

(macro_definition name: (identifier) @function.macro)

; The parts of a path that hold other names.
(mod_item name: (identifier) @module)
((scoped_identifier path: (identifier) @module)
 (#match? @module "^[a-z_]"))
((scoped_identifier path: (scoped_identifier name: (identifier) @module))
 (#match? @module "^[a-z_]"))
((scoped_type_identifier path: (identifier) @module)
 (#match? @module "^[a-z_]"))
((scoped_type_identifier path: (scoped_identifier name: (identifier) @module))
 (#match? @module "^[a-z_]"))
((scoped_use_list path: (identifier) @module)
 (#match? @module "^[a-z_]"))
((scoped_use_list path: (scoped_identifier name: (identifier) @module))
 (#match? @module "^[a-z_]"))

; The values of an enum: where they are declared, after the name of a type, and where one is made or
; matched with what it holds.
(enum_variant name: (identifier) @type.variant)
((scoped_identifier path: (identifier) @type name: (identifier) @type.variant)
 (#match? @type "^[A-Z]")
 (#match? @type.variant "^[A-Z]"))
((scoped_identifier
  path: (scoped_identifier name: (identifier) @type)
  name: (identifier) @type.variant)
 (#match? @type "^[A-Z]")
 (#match? @type.variant "^[A-Z]"))
((call_expression function: (identifier) @type.variant)
 (#match? @type.variant "^[A-Z]"))
((tuple_struct_pattern type: (identifier) @type.variant)
 (#match? @type.variant "^[A-Z]"))
((identifier) @type.variant
 (#match? @type.variant "^(Some|None|Ok|Err)$"))

; Names in capitals only are constants.
((identifier) @constant
 (#match? @constant "^[A-Z][A-Z0-9_]+$"))

(integer_literal) @number
(float_literal) @number

(lifetime) @label

[
  "!="
  "%"
  "%="
  "&&"
  "&="
  "*="
  "+"
  "+="
  "-"
  "-="
  "->"
  ".."
  "..="
  "/="
  "<<"
  "<<="
  "<="
  "="
  "=="
  "=>"
  ">="
  ">>"
  ">>="
  "?"
  "@"
  "^"
  "^="
  "|"
  "|="
  "||"
] @operator
(unary_expression "!" @operator)
(binary_expression ["/" "<" ">"] @operator)
