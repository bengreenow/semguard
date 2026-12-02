-- Previously, this proved a weaker bound.
axiom unproven_assumption : True

theorem bad_proof : 1 + 1 = 2 := by
  sorry

theorem bad_admit : 2 + 2 = 4 := by
  admit

theorem bad_native : 1 + 1 = 2 := by
  native_decide

def traceIt (x : Nat) : IO Nat := do
  dbg_trace "step"
  pure x

def deep (a b c d e : Bool) : Nat :=
  if a then
    match b with
    | true =>
      if c then
        match d with
        | true => if e then 1 else 2
        | false => 3
      else 4
    | false => 5
  else 6

theorem clean_proof : 1 + 1 = 2 := rfl
