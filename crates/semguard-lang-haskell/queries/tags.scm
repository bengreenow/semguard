; Haskell's declarations and references, with tags' captures (RFD0016).

(header module: (module) @name) @definition.module

(data_type name: (name) @name) @definition.type

(newtype name: (name) @name) @definition.type

(type_synonym name: (name) @name) @definition.type

(class name: (name) @name) @definition.interface

(function name: (variable) @name) @definition.function

(bind name: (variable) @name) @definition.variable

; Qualified call: `Prices.total lines`
(qualified
  module: (module) @receiver
  id: (variable) @name) @reference.call

; Unqualified function application: `total lines`
(apply
  function: (variable) @name) @reference.call

(name) @name @reference.type
