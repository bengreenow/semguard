class Order
  def process(x : Int32?, a : Bool, b : Bool, c : Bool, d : Bool, e : Bool)
    # TODO: fix later
    puts "debug"
    buf = uninitialized StaticArray(UInt8, 16)
    sleep 1
    v = x.not_nil!
    if a
      if b
        if c
          if d
            if e
              return v
            end
          end
        end
      end
    end
    0
  end
end
