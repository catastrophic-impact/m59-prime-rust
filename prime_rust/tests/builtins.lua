-- Test of the list/string built-ins ported on 2026-12-15 (run: boot.sh --lua prime_rust/tests --send 1 GetEqualChanceToHit; the handler is replaced by this test and returns the number of failures)
local function I(n) return bit.bor(268435456, bit.band(n, 268435455)) end
local fails = 0
local function check(name, cond) if not cond then fails = fails + 1; kerr("TEST FAIL " .. name) end end
local function items(l) local t = {}; while band_ and l ~= 0 and bit.band(l, -268435456) == 805306368 do t[#t + 1] = lfirst(l); l = lrest(l) end return t end
local function same(t, ...) local e = {...}; if #t ~= #e then return false end for i = 1, #e do if t[i] ~= e[i] then return false end end return true end
local function str(o, text) local s = call0(36, o); call2(35, o, s, dstr(text)); return s end
scripts["Settings.GetEqualChanceToHit"] = function(o)
  -- InsertListElem(list, n, value)
  local l = list({I(1), I(2), I(3)})
  check("insert middle", same(items(call3(113, o, l, I(2), I(9))), I(1), I(9), I(2), I(3)))
  check("insert head", same(items(call3(113, o, list({I(1)}), I(1), I(7))), I(7), I(1)))
  check("insert past the end", same(items(call3(113, o, list({I(1), I(2)}), I(9), I(5))), I(1), I(2), I(5)))
  check("insert into nil", same(items(call3(113, o, 0, I(3), I(5))), I(5)))
  -- DelLastListElem
  check("del last", same(items(call1(98, o, list({I(1), I(2), I(3)}))), I(1), I(2)))
  check("del last of one is nil", call1(98, o, list({I(1)})) == 0)
  -- IsListMatch
  check("match same", call2(115, o, list({I(1), list({I(2), I(3)})}), list({I(1), list({I(2), I(3)})})) == I(1))
  check("match differs nested", call2(115, o, list({I(1), list({I(2), I(3)})}), list({I(1), list({I(2), I(4)})})) == I(0))
  check("match different length", call2(115, o, list({I(1), I(2)}), list({I(1)})) == I(0))
  -- strings
  check("tonumber", call1(72, o, str(o, "  -42abc")) == I(-42))
  check("tonumber plain", call1(72, o, str(o, "17")) == I(17))
  local s = str(o, "Hello World, world")
  check("substitute hit", call3(37, o, s, dstr("WORLD"), dstr("there")) == I(1))
  check("substitute result", call2(31, o, s, dstr("Hello there, world")) == I(1))
  check("substitute miss", call3(37, o, s, dstr("xyz"), dstr("q")) == I(0))
  check("isstring", call1(30, o, s) == I(1) and call1(30, o, I(3)) == I(0))
  -- AppendTempString (38), IsList (107), CreateTable/IsTable (141/146)
  call0(39, o); call1(38, o, dstr("ab")); call1(38, o, I(42)); call1(38, o, s)
  call2(35, o, str(o, ""), 0)
  check("istring list", call1(107, o, list({I(1)})) == I(1) and call1(107, o, 0) == I(1) and call1(107, o, I(3)) == I(0))
  local t = call0(141, o)
  check("table", call1(146, o, t) == I(1) and call1(146, o, I(3)) == I(0))
  -- SendListMsg: Break returns FALSE after the first object whose reply is FALSE; plain sends to all and returns FALSE if any was
  local objs = list({270000000 * 0 + 536870912, 536870913})   -- tag 2 (object) 0 and 1
  check("sendlist runs", call3(13, o, objs, I(0), 0) ~= nil)
  -- LineOfSightView(angle, source row col finerow finecol, target ...): view frustum only (0 = east, 1024 = south; sideways limit |ey| <= 1.17 ex)
  local function los(ang, sr, sc, tr, tc) return callfn(69, o, {}, 1, {I(ang), I(sr), I(sc), I(0), I(0), I(tr), I(tc), I(0), I(0)}, {}) end
  check("view ahead east", los(0, 10, 10, 10, 12) == I(1))
  check("view behind east", los(0, 10, 10, 10, 8) == I(0))
  check("view beside east", los(0, 10, 10, 12, 10) == I(0))
  check("view 45 degrees east", los(0, 10, 10, 12, 12) == I(1))
  check("view ahead south", los(1024, 10, 10, 12, 10) == I(1))
  check("view behind south", los(1024, 10, 10, 8, 10) == I(0))
  check("view angle wraps", los(4096 + 1024, 10, 10, 12, 10) == I(1))
  return I(fails)
end
