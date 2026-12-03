pub fn bad_join(items: List(String), acc: String) -> String {
  case items {
    [] -> acc
    [first, ..rest] -> bad_join(rest, acc <> first)
  }
}
