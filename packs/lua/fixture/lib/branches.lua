local function branches(x, y)
  if x then g() else g() end
  if x then g() else h() end
  if x then g() elseif y then g() end
  if true then g() end
  while false do g() end
  while true do g() break end
  return x
end

return branches
