-- Monster.MoveTowardsCoords in Lua (port of monster.kod; the compiled Blakod is the test oracle). Lua 5.1 subset (LuaJIT).
local AI_MOVE_WALKTHROUGH_WALLS = 0x80
local function trunc(v) if v >= 0 then return math.floor(v) end return math.ceil(v) end
local function kod(v) return trunc(v / 16) end

scripts["Monster.MoveTowardsCoords"] = function(o)
  local self = o
  local iRow, iCol = arg("iRow"), arg("iCol")
  if tag(iRow) ~= T.INT or tag(iCol) ~= T.INT then return NIL end
  local iFineRow, iFineCol = arg("iFineRow"), arg("iFineCol")
  if bit.band(data(send(self, "GetBehavior")), AI_MOVE_WALKTHROUGH_WALLS) ~= 0 then return original() end   -- walks through walls: not ported
  local owner = getprop(self, "poOwner"); if tag(owner) ~= T.OBJECT then return original() end
  local rd = roomdata(send(data(owner), "GetRoomData")); if not rd then return original() end

  local sx = gridtoroo(data(getprop(self, "piCol")), data(getprop(self, "piFine_col")))
  local sy = gridtoroo(data(getprop(self, "piRow")), data(getprop(self, "piFine_row")))
  local ex, ey = gridtoroo(data(iCol), data(iFineCol)), gridtoroo(data(iRow), data(iFineRow))
  local x, y, flags = step_towards(rd, sx, sy, ex, ey, bit.bor(data(getprop(self, "piState")), 0), self)
  if not x then return FALSE end
  local kx, ky = kod(x), kod(y)
  local row, col, frow, fcol = trunc(ky / 64) + 1, trunc(kx / 64) + 1, math.fmod(ky, 64), math.fmod(kx, 64)

  setprop(self, "piState", INT(flags))
  send(self, "GetBehavior")   -- the Kod asks again before moving (NOT (GetBehavior & WALKTHROUGH) OR ReqMonsterMove); same message sequence as the compiled code
  local to = { new_row = INT(row), new_col = INT(col), new_finerow = INT(frow), new_finecol = INT(fcol), face_target = arg("face_target"), face_away = arg("face_away") }
  send(self, "MonsterOrient", to)
  send(data(owner), "SomethingMoved", { what = OBJ(self), speed = send(self, "GetMoveSpeed"), new_row = INT(row), new_col = INT(col), fine_row = INT(frow), fine_col = INT(fcol), non_monsters_only = TRUE })
  send(self, "MonsterOrient", to)
  return TRUE
end
