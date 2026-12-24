-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Doors with a lock. The door and its key have the same action id.
local doorway = include("doorway")
local doors = include("doors")
local closed, open = doorway.by(doors.locked, 1), doorway.by(doors.locked, 2)
local locked = doorway.by(doors.locked, 3)

-- Doors the map locks without the type of a locked one.
local always_locked = { [101] = true, [1001] = true }

on.use({
	type = doorway.types(closed, open, locked),
	run = function(use)
		local door = use.item
		local kind = door:type()
		if locked[kind] or closed[kind] and always_locked[door:action_id()] then
			use.player:message("It is locked.", "look")
		elseif closed[kind] then
			doorway.open(door, closed[kind][2])
		elseif not doorway.close(door, open[kind][1]) then
			use.player:refuse("Sorry, not possible.")
		end
	end,
})

on.use({
	type = doors.keys,
	run = function(use)
		local door = use.target
		if not door or not door:is_item() then
			return false
		end
		local kind = door:type()
		local row = locked[kind] or closed[kind] or open[kind]
		if not row or door:action_id() == 0 then
			return false
		elseif door:action_id() ~= use.item:action_id() then
			use.player:refuse("The key does not match.")
		elseif locked[kind] then
			doorway.open(door, row[2])
		elseif not doorway.close(door, row[3]) then
			use.player:refuse("Sorry, not possible.")
		end
	end,
})
