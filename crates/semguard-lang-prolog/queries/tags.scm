(clause
  term: (binary_operation
    left: (compound_term
      functor: (atom) @name)
    operator: ":-")) @definition.function

(clause
  term: (compound_term
    functor: (atom) @name)) @definition.function

(compound_term
  functor: (atom) @name) @reference.call
