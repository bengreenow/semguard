int g(void);

int branches(int x, int y) {
  if (x) { g(); } else { g(); }
  if (x) { g(); } else { y = 1; }
  if (x) { g(); } else if (y) { g(); }
  if (x) {} else {}
  int z = x ? 1 : 1;
  int w = x ? 1 : 2;
  while (x); { g(); }
  for (y = 0; y < x; y++);
  if (0) { g(); }
  if (x) { g(); }
  while (0) { g(); }
  while (1) { g(); break; }
  do { g(); } while (0);
  switch (x) {
  case 1:
    return 1;
    break;
  case 2:
    return 2;
  }
  return z + w;
  g();
}
