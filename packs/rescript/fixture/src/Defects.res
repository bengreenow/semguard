let firstItem = (xs: array<int>) => Belt.Array.getExn(xs, 0)
let unwrapOpt = (x: option<string>) => Option.getExn(x)
let rawField = (d) => Js.Dict.unsafeGet(d, "k")
