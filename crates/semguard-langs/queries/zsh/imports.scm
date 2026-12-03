; Zsh imports: `source ./lib.zsh` and `. ./lib.zsh`.
(command
  name: (command_name (word) @_src)
  argument: [
    (word) @import.path
    (string) @import.path
    (raw_string) @import.path
    (concatenation) @import.path
  ]
  (#match? @_src "^(source|\.)$"))
