local function bad_shadow(flag)
  local count = 1
  if flag then
    local count = 2
    return count
  end
  return count
end

local function bad_unused()
  local dead_val = 42
  return 0
end

local function bad_holes()
  local t = { 1, 2, 3 }
  t[2] = nil
  return #t
end

local function bad_openresty()
  ngx.log(ngx.INFO, "handling")
  os.execute("ls")
end

return { bad_shadow = bad_shadow, bad_unused = bad_unused, bad_holes = bad_holes, bad_openresty = bad_openresty }
