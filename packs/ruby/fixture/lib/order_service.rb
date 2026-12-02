# Previously, this returned a hash.
class OrderService
  def process(code, items)
    $shared_state = 1
    $stdout.puts("ok")
    eval(code)
    binding.pry
    x = compute(items) rescue nil

    begin
      risky
    rescue StandardError
    end

    deep(items)
  end

  def deep(items)
    if items.any?
      for item in items
        if item > 0
          while item > 1
            if item == 2
              return 2
            end
            item -= 1
          end
        end
      end
    end
    0
  end

  def clean
    begin
      risky
    rescue StandardError => e
      raise e
    end
  end
end
