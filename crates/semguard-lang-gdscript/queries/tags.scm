(function_definition
  name: (name) @name) @definition.function

(class_definition
  name: (name) @name) @definition.class

(enum_definition
  name: (name) @name) @definition.enum

(signal_statement
  (name) @name) @definition.function

(call
  (identifier) @name) @reference.call

(attribute_call
  (identifier) @name) @reference.call
