; Ruby's imports: `require "foo/bar"` and `require_relative "./foo/bar"`.

(call
  !receiver
  method: (identifier) @_req
  arguments: (argument_list (string) @import.path)
  (#match? @_req "^require(_relative)?$"))
