local ffi = require("ffi"); _G.ffi = ffi
-- Runtime for generated game scripts (tools/kod2lua output). Kod values are one 32-bit integer: tag in the top 4 bits, signed 28-bit data below.
-- Behaves like the compiled Blakod (same errors, same nil/int rules); a port of prime_next/src/rt.ts.
local band, bor, bnot, lshift, arshift = bit.band, bit.bor, bit.bnot, bit.lshift, bit.arshift
local floor, ceil, fmod, abs = math.floor, math.ceil, math.fmod, math.abs
local TINT = 1
function truthy(v) return arshift(lshift(v, 4), 4) ~= 0 end
function frame(params, size)   -- the locals of one handler run: parameters first (sent value or default), then locals (nil), then temporaries
  local L = {}
  for i = 1, size do L[i] = 0 end
  for i = 1, #params, 2 do L[(i + 1) / 2] = argi(params[i]) end
  return L
end
function bin(op, a, b)
  if op == "=" or op == "<>" then local eq = (band(arshift(a, 28), 15) == band(arshift(b, 28), 15) and arshift(lshift(a, 4), 4) == arshift(lshift(b, 4), 4)); if op == "<>" then eq = not eq end; return eq and 268435457 or 268435456 end
  if band(arshift(a, 28), 15) ~= TINT or band(arshift(b, 28), 15) ~= TINT then kerr("binary " .. op .. " on non-ints " .. band(arshift(a, 28), 15) .. "," .. band(arshift(b, 28), 15)); return 0 end
  local x, y, v = arshift(lshift(a, 4), 4), arshift(lshift(b, 4), 4)
  if op == "+" then v = x + y elseif op == "-" then v = x - y elseif op == "*" then v = imul(x, y)
  elseif op == "/" then if y == 0 then kerr("div by 0"); return 0 end; v = x / y; v = v >= 0 and floor(v) or ceil(v)
  elseif op == "%" then if y == 0 then kerr("mod by 0"); return 0 end; v = abs(fmod(x, y))
  elseif op == "and" then v = (x ~= 0 and y ~= 0) and 1 or 0 elseif op == "or" then v = (x ~= 0 or y ~= 0) and 1 or 0
  elseif op == "<" then v = x < y and 1 or 0 elseif op == ">" then v = x > y and 1 or 0 elseif op == "<=" then v = x <= y and 1 or 0 elseif op == ">=" then v = x >= y and 1 or 0
  elseif op == "&" then v = band(x, y) elseif op == "|" then v = bor(x, y)
  else error("binary " .. op) end
  return bor(band(a, -268435456), band(v, 268435455))
end
function and_(a, rhs) if truthy(a) then return bin("and", a, rhs()) end return bor(268435456, band(0, 268435455)) end   -- codeutil.c: the right side runs only when the left does not decide
function or_(a, rhs) if truthy(a) then return bor(268435456, band(1, 268435455)) end return bin("or", a, rhs()) end
function un(op, a)
  if band(arshift(a, 28), 15) ~= TINT then kerr("unary " .. op .. " on non-int"); return 0 end
  local x = arshift(lshift(a, 4), 4); return bor(band(a, -268435456), band(op == "not" and (x ~= 0 and 0 or 1) or op == "-" and -x or bnot(x), 268435455))
end
function list(items) return mklist(items) end
function incL(L, s, d, post)   -- ++ / -- on a local
  local v = L[s]; if band(arshift(v, 28), 15) ~= TINT then kerr("++ on non-int"); return v end
  L[s] = bor(band(v, -268435456), band(arshift(lshift(v, 4), 4) + d, 268435455)); if post then return v end return L[s]
end
function incP(P, i, d, post)   -- ++ / -- on a property of self
  local v = P[i]; if band(arshift(v, 28), 15) ~= TINT then kerr("++ on non-int"); return v end
  local n = bor(band(v, -268435456), band(arshift(lshift(v, 4), 4) + d, 268435455)); P[i] = n; if post then return v end return n
end

-- per-operator fast paths (both operands ints: no string compares); everything else goes through bin(), which reports the error like the compiled code
local TAGMASK, INT1, INT0 = -268435456, 268435457, 268435456
function add(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return bor(band(a, -268435456), band(arshift(lshift(a, 4), 4) + arshift(lshift(b, 4), 4), 268435455)) end return bin("+", a, b) end
function sub(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return bor(band(a, -268435456), band(arshift(lshift(a, 4), 4) - arshift(lshift(b, 4), 4), 268435455)) end return bin("-", a, b) end
function lt(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) < arshift(lshift(b, 4), 4) and INT1 or INT0 end return bin("<", a, b) end
function gt(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) > arshift(lshift(b, 4), 4) and INT1 or INT0 end return bin(">", a, b) end
function le(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) <= arshift(lshift(b, 4), 4) and INT1 or INT0 end return bin("<=", a, b) end
function ge(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) >= arshift(lshift(b, 4), 4) and INT1 or INT0 end return bin(">=", a, b) end
function eq(a, b) if a == b then return INT1 end return (band(arshift(a, 28), 15) == band(arshift(b, 28), 15) and arshift(lshift(a, 4), 4) == arshift(lshift(b, 4), 4)) and INT1 or INT0 end
function ne(a, b) if a == b then return INT0 end return (band(arshift(a, 28), 15) == band(arshift(b, 28), 15) and arshift(lshift(a, 4), 4) == arshift(lshift(b, 4), 4)) and INT0 or INT1 end
function band_(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return bor(band(a, -268435456), band(band(arshift(lshift(a, 4), 4), arshift(lshift(b, 4), 4)), 268435455)) end return bin("&", a, b) end

-- the same comparisons as Lua booleans, for conditions (non-int operands report the error and count as false, like the compiled code)
function ltb(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) < arshift(lshift(b, 4), 4) end return arshift(lshift(bin("<", a, b), 4), 4) ~= 0 end
function gtb(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) > arshift(lshift(b, 4), 4) end return arshift(lshift(bin(">", a, b), 4), 4) ~= 0 end
function leb(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) <= arshift(lshift(b, 4), 4) end return arshift(lshift(bin("<=", a, b), 4), 4) ~= 0 end
function geb(a, b) if band(a, TAGMASK) == INT0 and band(b, TAGMASK) == INT0 then return arshift(lshift(a, 4), 4) >= arshift(lshift(b, 4), 4) end return arshift(lshift(bin(">=", a, b), 4), 4) ~= 0 end
function eqb(a, b) return a == b or (band(a, TAGMASK) == band(b, TAGMASK) and arshift(lshift(a, 4), 4) == arshift(lshift(b, 4), 4)) end
function neb(a, b) return not (a == b or (band(arshift(a, 28), 15) == band(arshift(b, 28), 15) and arshift(lshift(a, 4), 4) == arshift(lshift(b, 4), 4))) end

-- lists: nodes are read straight from the server's memory (LP = int32_t[2 * node]: first, rest); the server calls lrefresh when that storage moves
LP, LCAP = nil, 0
function lrefresh(addr, cap) LP = ffi.cast("int32_t*", addr); LCAP = cap end
local LIST0 = 805306368   -- tag 3
function lfirst(l) if band(l, TAGMASK) == LIST0 then local i = arshift(lshift(l, 4), 4); if i < LCAP then return LP[2 * i] end end return 0 end
function lrest(l) if band(l, TAGMASK) == LIST0 then local i = arshift(lshift(l, 4), 4); if i < LCAP then return LP[2 * i + 1] end end return 0 end
function lnth(l, k)
  for _ = 2, arshift(lshift(k, 4), 4) do if band(l, TAGMASK) ~= LIST0 then return 0 end; l = LP[2 * arshift(lshift(l, 4), 4) + 1] end
  if band(l, TAGMASK) == LIST0 then return LP[2 * arshift(lshift(l, 4), 4)] end return 0
end
function llen(l) local c = 0; while band(l, TAGMASK) == LIST0 and arshift(lshift(l, 4), 4) < LCAP do c = c + 1; l = LP[2 * arshift(lshift(l, 4), 4) + 1] end return bor(268435456, band(c, 268435455)) end
