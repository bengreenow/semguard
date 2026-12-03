; Erlang's declarations and calls, with tags' captures (RFD0016).

(module_attribute name: (atom) @name) @definition.module

(record_decl name: (atom) @name) @definition.struct

(type_alias name: (type_name name: (atom) @name)) @definition.type

(fun_decl
  clause: (function_clause name: (atom) @name)) @definition.function

; Remote call: `prices:total(Lines)`
(call
  expr: (remote
    module: (remote_module module: (_) @receiver)
    fun: (atom) @name)) @reference.call

; Local call: `total(Lines)`
(call
  expr: (atom) @name) @reference.call

(behaviour_attribute name: (atom) @name) @reference.implementation
