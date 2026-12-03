use "debug"

actor OrderWorker
  fun process(a: Bool, b: Bool, c: Bool, d: Bool, e: Bool): U64 ? =>
    // TODO: fix later
    Debug.out("processing")
    @puts[I32]("hi".cstring())
    if a then
      if b then
        if c then
          if d then
            if e then
              error
            end
          end
        end
      end
    end
    0
