(function_definition
  declarator: (function_declarator
    declarator: (identifier) @name)) @definition.function

(class_implementation
  (identifier) @name) @definition.class

(class_interface
  (identifier) @name) @definition.interface

(call_expression
  function: (identifier) @name) @reference.call
