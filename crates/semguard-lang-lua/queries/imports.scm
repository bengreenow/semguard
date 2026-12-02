; Lua imports: `require("mod.sub")`.
(function_call
  name: (identifier) @_req
  arguments: (arguments (string) @import.path)
  (#eq? @_req "require"))
