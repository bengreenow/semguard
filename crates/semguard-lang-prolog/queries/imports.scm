; Prolog imports: `:- use_module(foo).`
(clause
  term: (unary_operation
    operand: (compound_term
      functor: (atom) @_um
      argument: (_) @import.path))
  (#eq? @_um "use_module"))
