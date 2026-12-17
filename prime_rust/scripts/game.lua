-- Game script (Lua 5.1 subset, run by LuaJIT). Edit and save while the server runs: it is reloaded.
local M = {}
function M.on_tick(n)
  return "tick " .. n .. ": 2 + 3 = " .. rust_add(2, 3) .. " (Rust function called from Lua); " .. (jit and jit.version or "no jit")
end
return M
