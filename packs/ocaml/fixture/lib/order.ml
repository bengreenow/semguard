(* Previously, this returned a float. *)
let process x items =
  let coerced = Obj.magic x in
  ignore coerced;
  print_endline "debug";
  if items = [] then failwith "empty"
  else if x < 0 then assert false
  else x

let deep a b c d e =
  if a then
    match b with
    | 0 ->
      if c then
        match d with
        | 0 -> if e then 1 else 2
        | _ -> 3
      else 4
    | _ -> 5
  else 6

let clean x =
  match x with
  | Some v -> Ok v
  | None -> Error "missing"
