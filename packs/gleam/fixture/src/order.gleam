import gleam/io

// ============ ORDERS ============
// TODO: fix later
// Refactored pipeline
// JIRA-42
// Note:
// Legacy handler
// Charge an order
// 🚀 ship it
pub fn charge(x: Int) -> Int {
  // let old = 0
  let assert Ok(n) = Ok(x)
  let _ = io.debug(n)
  echo n
  case n {
    1 -> case n {
      2 -> case n {
        3 -> case n {
          4 -> case n {
            5 -> panic as "boom"
            _ -> todo as "later"
          }
          _ -> 0
        }
        _ -> 0
      }
      _ -> 0
    }
    _ -> n
  }
}
