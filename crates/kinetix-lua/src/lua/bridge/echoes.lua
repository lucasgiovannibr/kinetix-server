-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Echo raids. The engine has the echoes, the raids and the wardens; here is
-- what only scripts know: the parts of the map, the rooms of bosses and the
-- achievements.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes

local echoes = {}

local WOKEN = { { "Echo Initiate", 1 }, { "Echo Hunter", 50 }, { "Echo Walker", 500 } }
local DEFEATED = { "Echo Conqueror", 100 }
-- ASSUMED(15.40): the notes tell that monsters killed there leave none; no
-- others come there either, as the forge touches nothing there.
local BEGINNERS = { Rookgaard = true, Newhaven = true }
local AT_ONCE = 1000

---------------------------------------------------------------- where they are

local function bar_places(areas)
	for _, zone in ipairs(Zone.getAll()) do
		if zone:getName():sub(1, 5) == "boss." then
			native.region_rule(zone.number, "bars_echoes", true)
		end
	end
	for _, part in pairs(areas.subareas) do
		local area = areas.areas[part.parent]
		if BEGINNERS[part.name] or area and BEGINNERS[area.name] then
			for _, rect in ipairs(part.rects or {}) do
				local x, y, _, width, height = unpack(rect)
				native.bar_echoes(x, y, x + width - 1, y + height - 1)
			end
		end
	end
end

local function begin()
	local map, areas = rawget(_G, "CyclopediaMap"), rawget(_G, "CyclopediaMapAreas")
	if not map or not areas then
		return
	end
	bar_places(areas)
	local done = 0
	repeat
		local births, list = native.birthplaces(done, AT_ONCE), {}
		for index, birth in ipairs(births) do
			list[index] = map.subareaAt({ x = birth[2], y = birth[3] }) or 0
		end
		native.echo_parts(done, list)
		done = done + #births
	until #births == 0
	native.start_echoes()
end

--------------------------------------------------------------------- players

-- Without a race, the player woke one.
function kinetix.hooks.echo(who, race, points)
	local player = classes.old(who)
	if not player or not player.addAchievementProgress then
		return
	end
	if not race then
		for _, it in ipairs(WOKEN) do
			player:addAchievementProgress(it[1], it[2])
		end
		return
	end
	if points > 0 then
		player:sendGameEvent(GAME_EVENT_LEADER_MONSTER_KILLED, race, points)
	end
	player:addAchievementProgress(DEFEATED[1], DEFEATED[2])
end

-------------------------------------------------------------------- monsters

function Monster:isEchoWarden()
	return native.echo_mark(self) == "warden"
end

function Monster:isEchoEmpowered()
	return native.echo_mark(self) == "empowered"
end

------------------------------------------------------------------- the staff

local USAGE = "Usage: /echo create[, normal | influenced | warden[, monster]] | next | list | warden | "
	.. "killed, monster | forget, monster"
local FORMATIONS = { normal = true, influenced = true, warden = true }
local NO_RACE = "There is no such monster in the Bestiary."

local function race_of(name)
	local kind = MonsterType(name)
	local race = kind and kind:raceId() or 0
	return race > 0 and race or nil
end

local function ahead(player)
	local position = player:getPosition()
	position:getNextPosition(player:getDirection())
	return position
end

local actions = {}

function actions.create(player, formation, name)
	if formation ~= "" and not FORMATIONS[formation] then
		return "The formation is normal, influenced or warden."
	end
	local race = race_of(name ~= "" and name or "dragon")
	if not race then
		return NO_RACE
	end
	local x, y, z = classes.xyz(ahead(player))
	if not native.place_echo(x, y, z, race, formation ~= "" and formation or nil) then
		return "There is no room for an echo in front of you."
	end
end

function actions.next(player)
	local from, best, least = player:getPosition(), nil, math.huge
	for _, echo in ipairs(native.echoes()) do
		local far = math.max(math.abs(echo[1] - from.x), math.abs(echo[2] - from.y)) + math.abs(echo[3] - from.z) * 100
		if far < least then
			best, least = echo, far
		end
	end
	if not best then
		return "There is no echo on the map."
	end
	-- Beside it: to stand on it is to wake it.
	for _, side in ipairs({ { 0, 1 }, { 1, 0 }, { 0, -1 }, { -1, 0 }, { 1, 1 }, { -1, 1 }, { 1, -1 }, { -1, -1 } }) do
		local position = Position(best[1] + side[1], best[2] + side[2], best[3])
		local tile = Tile(position)
		if tile and tile:isWalkable(false, false, false, false, true) then
			player:teleportTo(position)
			player:sendTextMessage(MESSAGE_EVENT_ADVANCE, ("Echo of %s."):format(MonsterType(best[4]):getName()))
			return
		end
	end
	return "There is no room beside the nearest echo."
end

function actions.list(player)
	player:sendTextMessage(MESSAGE_EVENT_ADVANCE, ("There are %d echoes on the map."):format(#native.echoes()))
end

function actions.warden(player)
	local tile = Tile(ahead(player))
	local monster = tile and tile:getTopCreature()
	if not monster or not monster:isMonster() then
		return "There is no monster in front of you."
	end
	if not native.make_warden(monster) then
		return "It cannot be a warden."
	end
end

local function noted(defeated, unchanged)
	return function(player, name)
		local race = race_of(name)
		if not race then
			return NO_RACE
		end
		return not native.set_warden_defeated(player, race, defeated) and unchanged or nil
	end
end
actions.killed = noted(true, "You already defeated an echo warden of it.")
actions.forget = noted(false, "You defeated no echo warden of it.")

function echoes.after_scripts()
	local command = TalkAction("/echo")
	function command.onSay(player, words, param)
		if rawget(_G, "logCommand") then
			logCommand(player, words, param)
		end
		local told = {}
		for index, text in ipairs(param:split(",")) do
			told[index] = text:trim():lower()
		end
		local act = actions[told[1] or ""]
		local problem = USAGE
		if act then
			problem = act(player, told[2] or "", told[3] or "")
		end
		if problem then
			player:sendCancelMessage(problem)
		end
		return true
	end
	command:separator(" ")
	command:groupType("god")
	command:register()
	kinetix.listen("startup", begin, function() end)
end

return echoes
