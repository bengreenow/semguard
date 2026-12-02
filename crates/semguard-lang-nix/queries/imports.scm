; Nix imports: `import ./foo.nix`.
(apply_expression
  function: (variable_expression name: (identifier) @_imp)
  argument: (path_expression) @import.path
  (#eq? @_imp "import"))
