-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Positions, tiles and the game itself, with the names of Canary.
local kinetix, parts = ...
local native, classes = kinetix.native, parts.classes
local old, all, type_of, code, xyz = classes.old, classes.all, classes.type_of, classes.code, classes.xyz

------------------------------------------------------------------- positions

local position_meta
local Position
Position, position_meta = classes.make("Position", nil, function(x, y, z, stackpos)
	if type(x) == "table" then
		return setmetatable({ x = x.x or 0, y = x.y or 0, z = x.z or 0, stackpos = x.stackpos }, position_meta)
	end
	return setmetatable({ x = x or 0, y = y or 0, z = z or 0, stackpos = stackpos }, position_meta)
end)
position_meta.has_objects = true

function position_meta.__add(one, other)
	return Position(one.x + (other.x or 0), one.y + (other.y or 0), one.z + (other.z or 0))
end

function position_meta.__sub(one, other)
	return Position(one.x - (other.x or 0), one.y - (other.y or 0), one.z - (other.z or 0))
end

function position_meta.__eq(one, other)
	return one.x == other.x and one.y == other.y and one.z == other.z
end

function Position:toString()
	return ("( %d, %d, %d )"):format(self.x, self.y, self.z)
end
position_meta.__tostring = Position.toString

function Position:getDistance(other)
	return math.max(math.abs(self.x - other.x), math.abs(self.y - other.y), math.abs(self.z - other.z))
end

function Position:getTile()
	return Tile(self)
end

function Position:isSightClear(other)
	return native.clear_line(self.x, self.y, self.z, xyz(other))
end

-- Positions of what is carried are not of any tile.
local CARRIED = 0xFFFF

function Position:sendMagicEffect(effect, only)
	if effect and effect > 0 and self.x ~= CARRIED then
		native.effect(self.x, self.y, self.z, effect, only)
	end
	return true
end

-- Only effects that go on until told otherwise.
function Position:removeMagicEffect(effect, only)
	local message = NetworkMessage()
	message:addByte(0x84)
	message:addPosition(self)
	message:addU16(effect)
	for _, player in ipairs(only and { only } or Game.getSpectators(self, true, true)) do
		message:sendToPlayer(player)
	end
	return true
end

function Position:sendDistanceEffect(other, effect, only)
	if only then
		error("Position.sendDistanceEffect for one player does not exist in Kinetix yet", 2)
	end
	local x, y, z = xyz(other)
	native.missile(self.x, self.y, self.z, x, y, z, effect)
	return true
end

function Position:sendSingleSoundEffect(sound)
	if self.x ~= CARRIED then
		native.sound(self.x, self.y, self.z, sound)
	end
	return true
end

----------------------------------------------------------------------- tiles

local tile_meta
local Tile
Tile, tile_meta = classes.make("Tile", nil, function(x, y, z)
	if type(x) == "table" then
		x, y, z = x.x, x.y, x.z
	end
	x, y, z = x or 0, y or 0, z or 0
	if x < 0 or x > 65535 or y < 0 or y > 65535 or z < 0 or z > 15 or not native.tile_exists(x, y, z) then
		return nil
	end
	return setmetatable({ x = x, y = y, z = z }, tile_meta)
end)
tile_meta.has_objects = true

function tile_meta.__eq(one, other)
	return one.x == other.x and one.y == other.y and one.z == other.z
end

function Tile:getPosition()
	return Position(self.x, self.y, self.z)
end

local function kinds(tile)
	return native.tile_types(tile.x, tile.y, tile.z)
end

local function held(tile, index)
	return index and old(native.tile_item(tile.x, tile.y, tile.z, index)) or nil
end

-- How many items there are below the creatures, with the ground, and above.
local function halves(tile, types)
	local below = 0
	for _, kind in ipairs(types) do
		if native.type(kind, "layer") == "loose" then
			break
		end
		below = below + 1
	end
	return below, #types - below
end

local function has_ground(types)
	return types[1] ~= nil and native.type(types[1], "layer") == "ground"
end

function Tile:getGround()
	return has_ground(kinds(self)) and held(self, 1) or nil
end

function Tile:getItemById(id, sub_type)
	local kind = type_of(id)
	for index, known in ipairs(kinds(self)) do
		if known == kind then
			local count = native.tile_count(self.x, self.y, self.z, index)
			if not sub_type or sub_type == -1 or count == sub_type then
				return held(self, index)
			end
		end
	end
end

function Tile:getItemCountById(id, sub_type)
	local kind, total = type_of(id), 0
	for index, known in ipairs(kinds(self)) do
		if known == kind then
			local count = native.tile_count(self.x, self.y, self.z, index)
			if not sub_type or sub_type == -1 or count == sub_type then
				total = total + (native.type(kind, "stackable") and count or 1)
			end
		end
	end
	return total
end

local roles = {
	[ITEM_TYPE_DEPOT or -1] = "depot", [ITEM_TYPE_MAILBOX or -1] = "mailbox",
	[ITEM_TYPE_TRASHHOLDER or -1] = "trash", [ITEM_TYPE_DOOR or -1] = "door",
	[ITEM_TYPE_MAGICFIELD or -1] = "field", [ITEM_TYPE_TELEPORT or -1] = "teleport",
	[ITEM_TYPE_BED or -1] = "bed", [ITEM_TYPE_KEY or -1] = "key", [ITEM_TYPE_RUNE or -1] = "rune",
}

local function with_role(tile, role)
	for index, known in ipairs(kinds(tile)) do
		if native.type(known, "role") == role then
			return held(tile, index)
		end
	end
end

function Tile:getItemByType(kind)
	if not roles[kind] then
		error("Tile.getItemByType of " .. tostring(kind) .. " does not exist in Kinetix yet", 2)
	end
	return with_role(self, roles[kind])
end

function Tile:getFieldItem()
	return with_role(self, "field")
end

function Tile:getTopTopItem()
	return held(self, native.tile_top(self.x, self.y, self.z, false))
end

function Tile:getTopDownItem()
	return held(self, native.tile_top(self.x, self.y, self.z, true))
end

local function creatures(tile)
	return native.tile_creatures(tile.x, tile.y, tile.z)
end

function Tile:getCreatures()
	local list = creatures(self)
	return #list > 0 and all(list) or nil
end

function Tile:getCreatureCount()
	return #creatures(self)
end

function Tile:getBottomCreature()
	return old(creatures(self)[1])
end

-- The latest to arrive stands on top.
function Tile:getTopCreature()
	local list = creatures(self)
	return old(list[#list])
end

-- No one can be invisible yet.
Tile.getTopVisibleCreature = Tile.getTopCreature
Tile.getBottomVisibleCreature = Tile.getBottomCreature

-- Without the ground, as Canary counts them. Always a list: most scripts count
-- it without asking whether there is one.
function Tile:getItems()
	local items = native.tile_items(self.x, self.y, self.z)
	if has_ground(kinds(self)) then
		table.remove(items, 1)
	end
	return all(items)
end

function Tile:getItemCount()
	local types = kinds(self)
	return #types - (has_ground(types) and 1 or 0)
end

function Tile:getTopItemCount()
	local types = kinds(self)
	return (halves(self, types)) - (has_ground(types) and 1 or 0)
end

function Tile:getDownItemCount()
	return select(2, halves(self, kinds(self)))
end

function Tile:getThingCount()
	return #kinds(self) + #creatures(self)
end

-- From the bottom up, starting at zero: ground, fixed items, creatures and
-- loose items.
function Tile:getThing(index)
	local below, above = halves(self, kinds(self))
	local list = creatures(self)
	if index < 0 or index >= below + above + #list then
		return nil
	elseif index < below then
		return held(self, index + 1)
	elseif index < below + #list then
		return old(list[#list - (index - below)])
	end
	return held(self, index - #list + 1)
end

function Tile:getTopVisibleThing()
	return self:getTopCreature() or self:getTopDownItem() or self:getTopTopItem() or self:getGround()
end

function Tile:hasProperty(property)
	for _, kind in ipairs(kinds(self)) do
		if classes.has_property(kind, property) then
			return true
		end
	end
	return false
end

-- Zones, as the map file has them.
local zones = {
	[TILESTATE_PROTECTIONZONE] = 1, [TILESTATE_NOPVPZONE] = 4,
	[TILESTATE_NOLOGOUT] = 8, [TILESTATE_PVPZONE] = 16,
}
local flag_roles = {
	[TILESTATE_TELEPORT] = "teleport", [TILESTATE_MAGICFIELD] = "field", [TILESTATE_MAILBOX] = "mailbox",
	[TILESTATE_TRASHHOLDER] = "trash", [TILESTATE_BED] = "bed", [TILESTATE_DEPOT] = "depot",
}

-- Some of these are asked together.
local function one_flag(self, flag)
	if zones[flag] then
		return bit.band(native.tile_flags(self.x, self.y, self.z), zones[flag]) ~= 0
	elseif flag == TILESTATE_BLOCKSOLID then
		return native.tile_is(self.x, self.y, self.z, "blocked")
	elseif flag == TILESTATE_BLOCKPATH then
		return native.tile_is(self.x, self.y, self.z, "avoided")
	elseif flag == TILESTATE_IMMOVABLEBLOCKSOLID then
		return native.tile_is(self.x, self.y, self.z, "walled")
	end
	local role = flag_roles[flag]
	local changes_floor = flag < TILESTATE_PROTECTIONZONE
	if not role and not changes_floor then
		error("Tile.hasFlag of " .. tostring(flag) .. " does not exist in Kinetix yet", 2)
	end
	for _, kind in ipairs(kinds(self)) do
		if role and native.type(kind, "role") == role or not role and native.type(kind, "floor_change") then
			return true
		end
	end
	return false
end

function Tile:hasFlag(flags)
	flags = tonumber(flags) or 0
	local floors = bit.band(flags, TILESTATE_FLOORCHANGE)
	if floors ~= 0 and one_flag(self, floors) then
		return true
	end
	local flag = TILESTATE_PROTECTIONZONE
	while flag <= flags do
		if bit.band(flags, flag) ~= 0 and one_flag(self, flag) then
			return true
		end
		flag = flag * 2
	end
	return false
end

-- Whether something may be put or stand there.
function Tile:queryAdd(thing, flags)
	flags = flags or 0
	if not native.tile_is(self.x, self.y, self.z, "ground") then
		return RETURNVALUE_NOTPOSSIBLE
	end
	if not classes.is_creature(thing) then
		return native.tile_is(self.x, self.y, self.z, "blocked") and RETURNVALUE_NOTENOUGHROOM or RETURNVALUE_NOERROR
	end
	local ignores = function(flag)
		return bit.band(flags, flag) ~= 0
	end
	if ignores(FLAG_PATHFINDING) and (self:hasFlag(TILESTATE_FLOORCHANGE) or self:hasFlag(TILESTATE_TELEPORT)) then
		return RETURNVALUE_NOTPOSSIBLE
	end
	if native.tile_is(self.x, self.y, self.z, "blocked") and not ignores(FLAG_IGNOREBLOCKITEM) then
		return RETURNVALUE_NOTENOUGHROOM
	end
	-- Players may stand together in protection zones only.
	if self:getCreatureCount() > 0 and not ignores(FLAG_IGNOREBLOCKCREATURE) and not self:hasFlag(TILESTATE_PROTECTIONZONE) then
		return RETURNVALUE_NOTPOSSIBLE
	end
	return RETURNVALUE_NOERROR
end

function Tile:addItem(id, count)
	return Game.createItem(id, count, self)
end

function Tile:addItemEx(item)
	return code(native.lay_down(item, self.x, self.y, self.z))
end

------------------------------------------------------------------------ game

local Game, game_meta = classes.make("Game")
game_meta.has_objects = true

-- Puts a small map in the place of what is there.
function Game.loadMap(path)
	native.lay_map(parts.folder .. "/" .. path)
end

-- More at once is a mistake in a script.
local MOST_ITEMS = 1000

function Game.createItem(id, count, position)
	local kind = type_of(id)
	if not kind then
		return nil
	end
	count = math.floor(count or 1)
	local list
	if native.type(kind, "stackable") then
		list = classes.piles(kind, count)
	elseif classes.has_amount(kind) then
		list = { count }
	else
		list = classes.piles(kind, math.max(1, count), 1)
	end
	if #list == 0 then
		return nil
	elseif #list > MOST_ITEMS then
		error("Game.createItem of too many items", 2)
	end
	local items = {}
	for index, units in ipairs(list) do
		local item = native.create(kind, units)
		if position and position.x ~= 0 then
			local x, y, z = xyz(position)
			if not native.tile_exists(x, y, z) or not native.lay_down(item, x, y, z) then
				return #items > 0 and items or nil
			end
		end
		items[index] = old(item)
	end
	return #items == 1 and items[1] or items
end

function Game.getWorldType()
	-- The enforced one had no blessings, unlike any official kind of world.
	return native.realm() == "optional-pvp" and WORLD_TYPE_NO_PVP or WORLD_TYPE_PVP
end

function Game.getPlayers()
	return all(native.players())
end

function Game.getPlayerCount()
	return #native.players()
end

-- There are none yet.
function Game.getNpcCount()
	return 0
end

-- How far scripts look when they do not say.
local VIEW = 11

function Game.getSpectators(position, floors, only_players, west, east, north, south)
	local x, y, z = xyz(position)
	west, east = west and west ~= 0 and west or VIEW, east and east ~= 0 and east or VIEW
	north, south = north and north ~= 0 and north or VIEW, south and south ~= 0 and south or VIEW
	local found = {}
	for _, creature in ipairs(native.around(x, y, z, math.max(west, east), math.max(north, south), floors or false)) do
		local at_x, at_y = native.creature_position(creature)
		local wanted = not only_players or native.creature(creature, "character")
		if wanted and at_x >= x - west and at_x <= x + east and at_y >= y - north and at_y <= y + south then
			found[#found + 1] = old(creature)
		end
	end
	return found
end

function Game.getReturnMessage(value)
	return parts.messages[value] or "Unknown error."
end

function Game.getExperienceForLevel(level)
	return math.floor(((level ^ 3) - 6 * (level ^ 2) + 17 * level - 12) * 50 / 3)
end

function Game.getClientVersion()
	return { min = 1540, max = 1540, string = "15.40" }
end

local ladders
function Game.getLadderIds()
	if not ladders then
		ladders = native.types_with_role("ladder")
	end
	return ladders
end

-- What one trains with, and how well, in percent.
function Game.getDummies()
	return native.dummies()
end

-- Only tiles the map already has.
function Game.createTile(x, y, z)
	return Tile(x, y, z) or error("Game.createTile of a new tile does not exist in Kinetix yet", 2)
end
