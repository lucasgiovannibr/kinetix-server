-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What all doors do: open, close and let no one be caught in between.
local OPEN_SOUND, CLOSE_SOUND = 2674, 2675

local doorway = {}

-- Rows of a list by one of their types. A few closed doors share the open one,
-- which then closes as the first of them.
function doorway.by(list, column)
	local found = {}
	for _, row in ipairs(list) do
		-- Some doors with a lock have no locked type.
		local kind = row[column]
		if kind then
			found[kind] = found[kind] or row
		end
	end
	return found
end

function doorway.types(...)
	local found = {}
	for _, map in ipairs({ ... }) do
		for kind in pairs(map) do
			found[#found + 1] = kind
		end
	end
	return found
end

function doorway.open(door, kind)
	if door:become(kind) then
		world.sound(door:position(), OPEN_SOUND)
	end
end

-- A free tile beside the door, first where people come out.
local function beside(position)
	for _, step in ipairs({ { 1, 0 }, { 0, 1 }, { 0, -1 }, { -1, 0 } }) do
		local tile = world.tile(position:offset(step[1], step[2]))
		if tile and tile:is_free() then
			return tile.position
		end
	end
end

-- Moves aside who and what is in the way. False if there is no room: a door
-- never closes on anyone, nor destroys what was left in it.
function doorway.clear(position)
	local tile = world.tile(position)
	local creatures, things = tile:creatures(), {}
	for _, item in ipairs(tile:items()) do
		if kind(item:type(), "movable") then
			things[#things + 1] = item
		end
	end
	if #creatures == 0 and #things == 0 then
		return true
	end
	local free = beside(position)
	if not free then
		return false
	end
	for _, creature in ipairs(creatures) do
		if not creature:teleport(free) then
			return false
		end
	end
	for _, item in ipairs(things) do
		if not item:move_to(free) then
			return false
		end
	end
	return true
end

function doorway.close(door, kind)
	local position = door:position()
	if not position or not doorway.clear(position) then
		return false
	end
	-- Clearing the way lets other scripts run, which may have closed it.
	if door:exists() and door:type() ~= kind then
		door:become(kind)
		world.sound(position, CLOSE_SOUND)
	end
	return true
end

return doorway
