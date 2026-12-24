-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Doors that let through only who has the level or did the quest. They open
-- for one player, who is taken in, and close behind.
local doorway = include("doorway")
local doors = include("doors")

-- On doors of level, the action id is the level plus this.
local FIRST_LEVEL = 1000

-- Some look like a plain door once open. Those that are have no action id.
local plain = doorway.by(doors.plain, 2)
local function is_plain(door)
	return door:action_id() == 0 and plain[door:type()] ~= nil
end

local function restrict(rows, refusal, may_pass)
	local closed, open = doorway.by(rows, 1), doorway.by(rows, 2)

	on.use({
		type = doorway.types(closed, open),
		run = function(use)
			local door, player = use.item, use.player
			local row = closed[door:type()]
			if not row then
				row = is_plain(door) and plain[door:type()] or open[door:type()]
				if not doorway.close(door, row[1]) then
					player:refuse("Sorry, not possible.")
				end
			elseif may_pass(player, door:action_id()) then
				doorway.open(door, row[2])
				player:teleport(door:position())
			else
				player:message(refusal)
			end
		end,
	})

	on.step_in({
		type = doorway.types(open),
		run = function(step)
			local player = step.creature
			if player:is_player() and not is_plain(step.item) and not may_pass(player, step.item:action_id()) then
				player:message(refusal)
				player:teleport(step.from)
			end
		end,
	})

	on.step_out({
		type = doorway.types(open),
		run = function(step)
			local row = open[step.item:type()]
			if row and not is_plain(step.item) and #world.tile(step.position):creatures() == 0 then
				doorway.close(step.item, row[1])
			end
		end,
	})
end

restrict(doors.level, "Only the worthy may pass.", function(player, mark)
	return mark > 0 and player:level() >= mark - FIRST_LEVEL
end)

restrict(doors.quest, "The door seems to be sealed against unwanted intruders.", function(player, mark)
	return mark > 0 and player:data("storage." .. mark) ~= nil
end)
