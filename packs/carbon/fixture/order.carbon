package Shop;

var global_count: i32 = 0;

fn Stub() {}

fn Run(a: bool, b: bool, c: bool, d: bool, e: bool) -> i32 {
  // TODO: fix later
  Core.Print("debug");
  let p: i32 = unsafe 1;
  if (a) {
    if (b) {
      if (c) {
        if (d) {
          if (e) {
            return p;
          }
        }
      }
    }
  }
  return 0;
}
