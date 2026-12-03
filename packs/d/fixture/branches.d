int g() { return 1; }

int branches(int x, int y) {
  if (x) { g(); } else { g(); }
  if (x) { g(); } else { y = 1; }
  while (x); { g(); }
  if (true) { g(); }
  if (x) { g(); }
  while (false) { g(); }
  return 1;
  g();
}

string escape(dchar c) {
  string fmt;
  if (c <= 0xFF) fmt = "\\u%04X"; else fmt = "\\U%08X";
  return fmt;
}

int pick(int x) {
  switch (x) {
    case 1:
      return 1;
    static if (true) {
      case 2:
        return 2;
    }
    default:
      return 0;
  }
}

alias Common = typeof(true ? 1 : 2.0);
