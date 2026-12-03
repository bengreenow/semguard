let bad_catch f =
  try f () with _ -> 0

let bad_partial xs opt =
  let _ = List.hd xs in
  Option.get opt

let bad_phys_eq s =
  s == "admin"

let good_struct_eq s =
  s = "admin"

let rec bad_concat acc xs =
  match xs with
  | [] -> acc
  | h :: t -> bad_concat (acc ^ h) t
