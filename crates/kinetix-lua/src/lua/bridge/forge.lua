-- Kinetix Server - Copyright (C) 2026 Lucas Giovanni
-- SPDX-License-Identifier: GPL-2.0-only

-- The Exaltation Forge and the monsters it touches, with the names of Canary.
local kinetix, parts = ...
local native, old = kinetix.native, parts.classes.old

function Player:openForge()
	native.open_forge(self)
	return true
end

function Player:closeForge()
	native.close_forge(self)
	return true
end

for index, name in ipairs({ "getForgeDusts", "getForgeDustLevel", "getForgeSlivers", "getForgeCores" }) do
	Player[name] = function(self)
		return native.forge(self)[index]
	end
end

-- What a script asks for is never negative nor beyond what can be kept.
local function amount(value)
	if type(value) ~= "number" or value ~= value then
		error("an amount is needed, not " .. tostring(value), 3)
	end
	return math.floor(math.max(0, math.min(value, 65535)))
end

function Player:setForgeDusts(dust)
	native.set_dust(self, amount(dust))
	return true
end

function Player:addForgeDusts(dust)
	native.set_dust(self, amount(self:getForgeDusts() + amount(dust)))
	return true
end

function Player:removeForgeDusts(dust)
	native.set_dust(self, amount(self:getForgeDusts() - amount(dust)))
	return true
end

function Player:addForgeDustLevel(more)
	native.set_dust_limit(self, amount(self:getForgeDustLevel() + amount(more)))
	return true
end

function Player:removeForgeDustLevel(less)
	native.set_dust_limit(self, amount(self:getForgeDustLevel() - amount(less)))
	return true
end

function Monster:getForgeStack()
	return native.forge_stacks(self)
end

function Monster:isForgeable()
	return native.is_touchable(self)
end

function Monster:getMonsterForgeClassification()
	if native.fiendish_left(self) then
		return FORGE_FIENDISH_MONSTER
	end
	return native.forge_stacks(self) > 0 and FORGE_INFLUENCED_MONSTER or FORGE_NORMAL_MONSTER
end

-- The time of day, in seconds, when it is no longer fiendish.
function Monster:getTimeToChangeFiendish()
	local left = native.fiendish_left(self)
	return left and os.time() + math.floor(left / 1000) or 0
end

function Monster:clearFiendishStatus()
	native.release(self)
	return true
end

local function numbers(list)
	for index, monster in ipairs(list) do
		list[index] = old(monster):getId()
	end
	return list
end

function Game.getFiendishMonsters()
	return numbers(native.fiendish())
end

function Game.getInfluencedMonsters()
	return numbers(native.influenced())
end

function Game.makeFiendishMonster(id)
	local monster = Monster(id)
	return monster and native.make_fiendish(monster) and monster:getId() or 0
end

function Game.addInfluencedMonster(monster, level)
	monster = Monster(monster)
	return monster ~= nil and native.influence(monster, level and math.max(1, math.min(level, 5)))
end

local function release(id)
	local monster = Monster(id)
	if not monster or native.forge_stacks(monster) == 0 then
		return false
	end
	native.release(monster)
	return true
end

Game.removeFiendishMonster = release
Game.removeInfluencedMonster = release

return {}
