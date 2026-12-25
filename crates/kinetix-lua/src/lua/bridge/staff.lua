-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- What the commands of the staff ask of the server.
local kinetix, parts = ...
local native = kinetix.native
local classes = parts.classes

function Creature:isInGhostMode()
	return native.hidden(self)
end

function Player:setGhostMode(hidden)
	return native.hide(self, hidden == true)
end

-- Here an address is a text, as it may also be of the newer kind.
function Player:getIp()
	return native.address(self) or 0
end

function Game.convertIpToString(address)
	return address == 0 and "none" or tostring(address)
end

local gates = {
	[GAME_STATE_NORMAL] = "open",
	[GAME_STATE_CLOSED] = "closed",
	[GAME_STATE_MAINTAIN] = "maintenance",
}
local states = { open = GAME_STATE_NORMAL, closed = GAME_STATE_CLOSED, maintenance = GAME_STATE_MAINTAIN }

function Game.getGameState()
	return classes.loading and GAME_STATE_INIT or states[native.gate()]
end

function Game.setGameState(state)
	if state == GAME_STATE_SHUTDOWN then
		native.shut_down()
	elseif gates[state] then
		native.set_gate(gates[state])
	else
		error("the server cannot be put in the state " .. tostring(state), 2)
	end
	return true
end

-- Who sells characters is the website, so no sale waits for the world.
function Game.processCharacterAuctions()
	return true
end

classes.replace("saveServer", function()
	native.save_all()
	return true
end)

classes.replace("cleanMap", function()
	return native.clean_map()
end)
