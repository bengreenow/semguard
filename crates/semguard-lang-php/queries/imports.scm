; PHP's imports: `use App\Shop\Order;` (with optional `as Alias`) and `require`/`include`.

(namespace_use_clause
  [
    (qualified_name) @import.path
    (name) @import.path
  ]
  alias: (name)? @import.alias)

(include_expression (string) @import.path)
(include_once_expression (string) @import.path)
(require_expression (string) @import.path)
(require_once_expression (string) @import.path)
