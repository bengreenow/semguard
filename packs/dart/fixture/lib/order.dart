int process(dynamic raw, bool a, bool b, bool c, bool d, bool e) {
  // TODO: fix later
  print(raw);
  sleep(const Duration(seconds: 1));
  try {
    if (a) {
      if (b) {
        if (c) {
          if (d) {
            if (e) {
              return 1;
            }
          }
        }
      }
    }
  } catch (err) {
  }
  return 0;
}
