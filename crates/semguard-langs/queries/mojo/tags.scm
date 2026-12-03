(function_definition
  name: (identifier) @name) @definition.function

(struct_definition
  name: (identifier) @name) @definition.struct

(trait_definition
  name: (identifier) @name) @definition.interface

(enum_definition
  name: (identifier) @name) @definition.enum

(call
  function: (identifier) @name) @reference.call
