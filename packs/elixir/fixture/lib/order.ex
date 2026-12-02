# Previously, this returned a keyword list.
defmodule Shop.Order do
  def process(code, name) do
    IO.inspect(name)
    dbg(code)
    IEx.pry()
    _atom = String.to_atom(name)
    Code.eval_string(code)
  end

  def deep(a, b, c, d, e) do
    if a do
      case b do
        1 ->
          if c do
            case d do
              2 ->
                if e do
                  :ok
                end
            end
          end
      end
    end
  end

  def clean(name) do
    String.to_existing_atom(name)
  end
end
