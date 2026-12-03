{ x, y }:
{
  same = if x then 1 else 1;
  different = if x then 1 else 2;
  chained = if x then 1 else if y then 1 else 2;
}
