; Bash's declarations and commands, with tags' captures (RFD0016).

(function_definition name: (word) @name) @definition.function

(variable_assignment name: (variable_name) @name) @definition.variable

(command
  name: (command_name (word) @name)) @reference.call
