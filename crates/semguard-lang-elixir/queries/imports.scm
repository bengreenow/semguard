; Elixir's imports: `alias`, `import`, `require`, `use`.

(call
  target: (identifier) @_imp
  (arguments (alias) @import.path)
  (#any-of? @_imp "alias" "import" "require" "use"))
