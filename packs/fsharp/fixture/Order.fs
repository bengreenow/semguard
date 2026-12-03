module Shop.Order

let run a b c d e =
    // TODO: fix later
    let mutable x = 0
    printfn "%d" x
    ignore (x + 1)
    if a then
        if b then
            if c then
                if d then
                    if e then failwith "bad"
                    else 1
                else 0
            else 0
        else 0
    else 0
