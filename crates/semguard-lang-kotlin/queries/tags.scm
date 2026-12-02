; Kotlin's declarations and the names it writes, with tags' captures (RFD0016).

(class_declaration name: (identifier) @name) @definition.class

(object_declaration name: (identifier) @name) @definition.class

(function_declaration name: (identifier) @name) @definition.function

(property_declaration
  (variable_declaration (identifier) @name)) @definition.field

; `user.save()` / `Prices.total(lines)`
(call_expression
  (navigation_expression
    (expression) @receiver
    (identifier) @name)) @reference.call

; `total(lines)`
(call_expression
  (identifier) @name) @reference.call

(delegation_specifier
  (user_type (identifier) @name)) @reference.implementation

(delegation_specifier
  (constructor_invocation
    (user_type (identifier) @name))) @reference.implementation

(user_type (identifier) @name) @reference.type
