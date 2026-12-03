<?php
declare(strict_types=1);
function g() { return 1; }

function branches($x, $y) {
  if ($x) { g(); } else { g(); }
  if ($x) { g(); } else { $y = 1; }
  if ($x) { g(); } elseif ($y) { g(); }
  while ($x); { g(); }
  if (true) { g(); }
  if ($x) { g(); }
  while (false) { g(); }
  while (true) { g(); break; }
  return 1;
  g();
}
