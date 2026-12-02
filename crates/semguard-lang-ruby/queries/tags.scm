; Ruby's declarations and the names it writes, with tags' captures (RFD0016).

(class
  name: [
    (constant) @name
    (scope_resolution name: (constant) @name)
  ]) @definition.class

(module
  name: [
    (constant) @name
    (scope_resolution name: (constant) @name)
  ]) @definition.module

(method name: (_) @name) @definition.method

(singleton_method name: (_) @name) @definition.method

(superclass
  [
    (constant) @name
    (scope_resolution) @name
  ]) @reference.implementation

(call
  receiver: (_) @receiver
  method: (identifier) @name) @reference.call

(call
  !receiver
  method: (identifier) @name) @reference.call

(scope_resolution) @name @reference.type

(constant) @name @reference.type
