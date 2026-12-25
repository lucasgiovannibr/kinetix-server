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

-------------------------------------------------------- gifts and corrections

-- A bag is made for each gift, so there is none to look for: what comes back
-- only says whose chest it is.
function Player:getReward()
	return { chest_of = self }
end

function Player:addItemBatchToPaginedContainer(reward, item, count)
	if type(reward) ~= "table" or not reward.chest_of then
		error("things can only be added this way to a reward chest", 2)
	end
	return native.give_reward(reward.chest_of, item, count)
end

function Player:resetCharmsBestiary()
	native.reset_charms(self)
	return true
end

function Player:unlockAllCharmRunes()
	native.open_charms(self)
	return true
end

-- How long a red and a black skull last, in seconds.
local LASTS = { [SKULL_RED] = 30 * 24 * 60 * 60, [SKULL_BLACK] = 45 * 24 * 60 * 60 }

function Creature:setSkull(skull)
	skull = tonumber(skull) or -1
	return self:isPlayer() and native.set_skull(self, skull, LASTS[skull] or 0) or false
end

function Player:setSkullTime(seconds)
	return native.set_skull(self, self:getSkull(), math.max(0, tonumber(seconds) or 0))
end

function Player:sendIconBakragore(level)
	local msg = NetworkMessage()
	msg:addByte(0xA2)
	msg:addU64(0)
	msg:addByte(math.max(0, math.min(10, tonumber(level) or 0)))
	return msg:sendToPlayer(self)
end
