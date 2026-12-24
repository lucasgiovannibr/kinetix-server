-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Doors anyone opens and closes.
local doorway = include("doorway")
local doors = include("doors")
local closed, open = doorway.by(doors.plain, 1), doorway.by(doors.plain, 2)
-- See restricted.lua.
for _, row in ipairs(doors.level) do
	open[row[2]] = nil
end

on.use({
	type = doorway.types(closed, open),
	run = function(use)
		local row = closed[use.item:type()]
		if row then
			doorway.open(use.item, row[2])
		elseif not doorway.close(use.item, open[use.item:type()][1]) then
			use.player:refuse("Sorry, not possible.")
		end
	end,
})
