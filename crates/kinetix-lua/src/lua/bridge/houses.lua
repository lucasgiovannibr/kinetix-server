-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Houses as Canary's scripts know them. An object holds only the number of
-- the house. They change hands in the Cyclopedia, so the ways Canary has to
-- sell them by command are not here.
local kinetix, parts = ...
local native = kinetix.native
local classes = parts.classes

local House, meta
House, meta = classes.make("House", nil, function(number)
	return type(number) == "number" and native.house_name(number) and setmetatable({ number = number }, meta) or nil
end)
meta.has_objects = true
meta.__eq = function(one, other)
	return one.number == other.number
end

function Tile:getHouse()
	return House(native.house_at(self.x, self.y, self.z))
end

function Game.getHouses()
	local list = native.houses()
	for index, number in ipairs(list) do
		list[index] = House(number)
	end
	return list
end

function Player:getHouse()
	local character = self:getGuid()
	for _, number in ipairs(native.houses()) do
		if native.house(number, "owner") == character then
			return House(number)
		end
	end
end

-- Canary asks for this before showing the list, which here is one step.
function Player:setEditHouse(house, list)
	return house:canEditAccessList(list, self)
end

function Player:sendHouseWindow(house, list)
	return native.house_show(self, house.number, list)
end

function House:getId()
	return self.number
end

function House:getName()
	return native.house_name(self.number)
end

function House:getTown()
	return Town(native.house(self.number, "town"))
end

function House:getExitPosition()
	return Position(native.house_entry(self.number))
end

function House:getRent()
	return native.house(self.number, "rent")
end

function House:getPrice()
	return self:getTileCount() * configManager.getNumber(configKeys.HOUSE_PRICE_PER_SQM)
end

-- Zero for nobody.
function House:getOwnerGuid()
	return native.house(self.number, "owner")
end

-- Zero for nobody; anyone else has to be in the world.
function House:setHouseOwner(character)
	if character == 0 then
		return native.house_give(self.number)
	end
	for _, player in ipairs(Game.getPlayers()) do
		if player:getGuid() == character then
			return native.house_give(self.number, player)
		end
	end
	return false
end

local function tiles(places)
	local list = {}
	for index, place in ipairs(places) do
		list[index] = Tile(place[1], place[2], place[3])
	end
	return list
end

function House:getTiles()
	return tiles(native.house_tiles(self.number))
end

function House:getTileCount()
	return #native.house_tiles(self.number)
end

function House:getItems()
	local list = {}
	for _, tile in ipairs(self:getTiles()) do
		for _, item in ipairs(tile:getItems() or {}) do
			list[#list + 1] = item
		end
	end
	return list
end

function House:hasItemOnTile()
	for _, item in ipairs(self:getItems()) do
		if item:getType():isMovable() then
			return true
		end
	end
	return false
end

function House:getBedCount()
	return native.house(self.number, "beds")
end

function House:getDoors()
	local list = {}
	for _, tile in ipairs(tiles(native.house_doors(self.number))) do
		for _, item in ipairs(tile:getItems() or {}) do
			if item:getType():isDoor() then
				list[#list + 1] = item
			end
		end
	end
	return list
end

function House:getDoorCount()
	return #native.house_doors(self.number)
end

function House:getDoorIdByPosition(position)
	return native.house_door(self.number, position.x, position.y, position.z)
end

function House:canEditAccessList(list, player)
	return native.house_may_edit(self.number, list, player)
end

function House:getAccessList(list)
	return native.house_list(self.number, list) or false
end

function House:setAccessList(list, text)
	return native.house_write(self.number, list, text)
end

function House:kickPlayer(player, other)
	local there = other:getTile():getHouse()
	return there == self and (native.house_kick(player, other))
end

function House:isInvited(player)
	return native.house_invites(self.number, player)
end
