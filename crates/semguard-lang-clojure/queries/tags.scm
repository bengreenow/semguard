(list_lit
  .
  (sym_lit (sym_name) @_kw)
  .
  (sym_lit (sym_name) @name)
  (#match? @_kw "^(defn|defn-|defmacro|def|defprotocol|defrecord|deftype|ns)$")) @definition.function
