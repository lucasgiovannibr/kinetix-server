-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Zones and callbacks of whole systems, with the names of Canary.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old = classes.old

----------------------------------------------------------------------- zones

local by_name, by_number = {}, {}

local Zone, zone_meta
Zone, zone_meta = classes.make("Zone", nil, function(name)
	if type(name) ~= "string" then
		error("a zone needs a name", 2)
	end
	if not by_name[name] then
		local zone = setmetatable({ name = name, number = native.region() }, zone_meta)
		by_name[name], by_number[zone.number] = zone, zone
	end
	return by_name[name]
end)

zone_meta.has_objects = true

function Zone:getName()
	return self.name
end

function Zone.getByName(name)
	return by_name[name]
end

local function at(position)
	local zones = {}
	for _, number in ipairs(native.regions_at(classes.xyz(position))) do
		zones[#zones + 1] = by_number[number]
	end
	return zones
end

Zone.getByPosition = at
Position.getZones = at

function Creature:getZones()
	local position = self:getPosition()
	return position and at(position) or {}
end

function Zone.getAll()
	local all = {}
	for _, zone in pairs(by_name) do
		all[#all + 1] = zone
	end
	return all
end

local function mark(zone, one, other, inside)
	local x, y, z = classes.xyz(one)
	native.region_mark(zone.number, x, y, z, other.x, other.y, other.z, inside)
	return true
end

function Zone:addArea(one, other)
	return mark(self, one, other, true)
end

function Zone:subtractArea(one, other)
	return mark(self, one, other, false)
end

-- There is no list to renew: who is inside is looked up each time.
function Zone:refresh()
	return true
end

local function positions(numbers)
	local list = {}
	for index = 1, #numbers, 3 do
		list[#list + 1] = Position(numbers[index], numbers[index + 1], numbers[index + 2])
	end
	return list
end

function Zone:getPositions()
	return positions(native.region_tiles(self.number))
end

-- Random places for that many monsters: never in a protection zone or house.
function Zone:monsterPlaces(amount)
	return positions(native.region_monster_places(self.number, amount))
end

function Zone:getCreatures()
	return classes.all(native.region_creatures(self.number))
end

local function only(name, wanted)
	Zone[name] = function(self)
		local found = {}
		for _, creature in ipairs(self:getCreatures()) do
			if native.creature(creature, "kind") == wanted then
				found[#found + 1] = creature
			end
		end
		return found
	end
end
only("getPlayers", "player")
only("getMonsters", "monster")
only("getNpcs", "npc")

function Zone:getItems()
	local list = {}
	for _, position in ipairs(self:getPositions()) do
		local tile = Tile(position)
		for _, item in ipairs(tile and tile:getItems() or {}) do
			list[#list + 1] = item
		end
	end
	return list
end

function Zone:setRemoveDestination(position)
	self.destination = Position(position)
	return true
end

function Zone:getRemoveDestination()
	return self.destination
end

function Zone:removePlayers()
	for _, player in ipairs(self:getPlayers()) do
		player:teleportTo(self.destination or player:getTown():getTemplePosition())
	end
	return true
end

local function clear(name, list)
	Zone[name] = function(self)
		for _, creature in ipairs(self[list](self)) do
			creature:remove()
		end
		return true
	end
end
clear("removeMonsters", "getMonsters")
clear("removeNpcs", "getNpcs")

------------------------------------------------------------------- callbacks

local called = {
	zoneAfterCreatureEnter = {}, zoneAfterCreatureLeave = {}, playerOnLoginComplete = {},
	playerOnRequestQuestLog = {}, playerOnRequestQuestLine = {}, playerOnStorageUpdate = {},
	playerOnKill = {}, playerOnThink = {}, partyOnDisband = {},
	monsterOnDropLoot = {}, monsterPostDropLoot = {}, creatureOnCombat = {},
}
-- What the engine does by itself, by the names Canary gives them.
parts.is_done = {
	MonsterOnDropLootBaseEvent = true, StancesCreatureOnCombat = true, TaskboardCreatureOnCombat = true,
}

local EventCallback, callback_meta
EventCallback, callback_meta = classes.make("EventCallback", nil, function(name)
	return setmetatable({ name = name }, callback_meta)
end)
callback_meta.has_objects = true

function EventCallback:type(kind)
	rawset(self, "kind", kind)
	return true
end

function EventCallback:register()
	for key, run in pairs(self) do
		if type(run) == "function" then
			if parts.is_done[self.name] then
				parts.ignore("callback " .. key .. ", which the engine does")
			elseif called[key] then
				table.insert(called[key], kinetix.keep(run, run))
			else
				parts.ignore("callback " .. key)
			end
		end
	end
	return true
end

local function call(kind, ...)
	for _, number in ipairs(called[kind]) do
		if kinetix.can_run(number) then
			local ok, reason = pcall(kinetix.run, number, ...)
			if not ok then
				native.log("error", ("script error in %s: %s"):format(kind, tostring(reason)))
			end
		end
	end
end

parts.callbacks = call

function parts.has_callbacks(kind)
	return called[kind][1] ~= nil
end

function kinetix.hooks.region(who, number, entered)
	local zone, creature = by_number[number], old(who)
	if zone and creature then
		call(entered and "zoneAfterCreatureEnter" or "zoneAfterCreatureLeave", zone, creature)
	end
end

kinetix.listen("login", function(who)
	call("playerOnLoginComplete", old(who))
end, function() end)

-- After the library, which has its own way.
function parts.zone_rules()
	function Zone:blockFamiliars()
		return native.region_rule(self.number, "bars_servants", true)
	end
	function Zone:trapMonsters()
		return native.region_rule(self.number, "keeps_monsters", true)
	end
	classes.own(Zone.blockFamiliars)
	classes.own(Zone.trapMonsters)
end
