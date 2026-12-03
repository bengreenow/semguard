package com.acme.shop;

class Branches {
  static int g() { return 1; }

  static int check(int x, int y) {
    if (x > 0) { g(); } else { g(); }
    if (x > 0) { g(); } else { y = 1; }
    if (x > 0) { g(); } else if (y > 0) { g(); }
    int z = x > 0 ? 1 : 1;
    while (x > 0); { g(); }
    if (true) { g(); }
    if (x > 0) { g(); }
    while (false) { g(); }
    while (true) { g(); break; }
    if (x > 0) {
      g();
    } else {
      if (y > 0) { g(); }
      g();
      if (y > 0) { y = 2; }
    }
    String pad = x > 0 ? " " : "  ";
    return z + pad.length();
  }
}
