-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- Keeps a player from speaking: "/mute Name, 30" for half an hour and
-- "/unmute Name" to end it. It goes on where it was if the player leaves.
local GAMEMASTER = 4
local USUAL, LONGEST = 10, 7 * 24 * 60 -- minutes

local function find(player, name)
	local other = world.player_named(name:match("^%s*(.-)%s*$"))
	if not other then
		player:refuse("A player with this name is not online.")
	end
	return other
end

on.say({
	words = "/mute",
	access = GAMEMASTER,
	run = function(player, _, param)
		local name, minutes = param:match("^([^,]+),%s*(%d+)%s*$")
		name, minutes = name or param, tonumber(minutes) or USUAL
		if name == "" or name:find(",", 1, true) or minutes < 1 or minutes > LONGEST then
			return player:refuse(("Use: /mute name, minutes (from 1 to %d)."):format(LONGEST))
		end
		local other = find(player, name)
		if not other then
			return
		end
		if not other:silence(minutes * 60) then
			return player:refuse("You cannot mute someone of the staff.")
		end
		other:message(("You were muted for %d minute%s."):format(minutes, minutes > 1 and "s" or ""), "look")
		player:message(("%s is muted for %d minute%s."):format(other:name(), minutes, minutes > 1 and "s" or ""), "look")
	end,
})

on.say({
	words = "/unmute",
	access = GAMEMASTER,
	run = function(player, _, param)
		local other = param ~= "" and find(player, param)
		if not other then
			return
		end
		if other:silent_for() == 0 then
			return player:refuse("That player is not muted.")
		end
		other:silence(0)
		other:message("You may speak again.", "look")
		player:message(("%s may speak again."):format(other:name()), "look")
	end,
})
