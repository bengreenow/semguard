(module
  (memory 1)
  (table 1 funcref)
  (func $run (param i32) (result i32)
    ;; TODO: fix later
    nop
    (memory.grow (i32.const 1))
    drop
    (call_indirect (param i32) (i32.const 0) (i32.const 0))
    unreachable))
