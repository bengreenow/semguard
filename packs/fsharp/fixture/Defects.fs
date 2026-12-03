module Defects

let badCast (x: obj) : string =
    x :?> string

let badSync (work: Async<int>) =
    Async.RunSynchronously work
