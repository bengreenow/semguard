; Julia declarations and calls (RFD0016).
(module_definition name: (identifier) @name) @definition.module
(function_definition (signature (call_expression (identifier) @name))) @definition.function
(struct_definition (type_head (identifier) @name)) @definition.struct
(call_expression (identifier) @name) @reference.call
