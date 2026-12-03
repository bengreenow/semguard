int g() => 1;

int branches(int x, int y) {
  if (x > 0) { g(); } else { g(); }
  if (x > 0) { g(); } else { y = 1; }
  var m = {'a': 1, 'b': 2, 'a': 3};
  var n = {'a': 1, 'b': 2};
  return m['a']! + n['a']!;
  g();
}

Iterable<int> parts(int p, List<int> s) {
  return (p != -1) ? s.take(s.length - 1) : s;
}
