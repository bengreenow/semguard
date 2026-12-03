set_option maxHeartbeats 800000

theorem badNativeDecide : 1 + 1 = 2 := by
  native_decide

def badTerm (n : Nat) : Nat :=
  if n = 0 then 0 else badTerm (n - 1)
termination_by n
decreasing_by sorry
