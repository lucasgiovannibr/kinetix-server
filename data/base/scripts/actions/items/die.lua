local die = Action()

-- Dice do not work in depots.
-- ASSUMED(15.40): a depot is a protection zone with a depot locker in view; the message is not published
local function isInDepot(position)
	local tile = Tile(position)
	if not tile or not tile:hasFlag(TILESTATE_PROTECTIONZONE) then
		return false
	end
	for x = -8, 8 do
		for y = -6, 6 do
			local near = Tile(Position(position.x + x, position.y + y, position.z))
			if near and near:hasFlag(TILESTATE_DEPOT) then
				return true
			end
		end
	end
	return false
end

function die.onUse(player, item, fromPosition, target, toPosition, isHotkey)
	local position = item:getPosition()
	if isInDepot(player:getPosition()) then
		player:sendCancelMessage(RETURNVALUE_NOTPOSSIBLE)
		return true
	end
	local value = math.random(1, 6)
	local isInGhostMode = player:isInGhostMode()

	if not isInGhostMode then
		position:sendMagicEffect(CONST_ME_CRAPS)

		local spectators = Game.getSpectators(position, false, true, 3, 3)
		for _, spectator in ipairs(spectators) do
			player:say(player:getName() .. " rolled a " .. value .. ".", TALKTYPE_MONSTER_SAY, isInGhostMode, spectator, position)
		end
	end

	if value == 6 then
		local rolledSixCount = player:kv():get("die-rolled-six") or 0
		player:kv():set("die-rolled-six", rolledSixCount + 1)

		if rolledSixCount == 2 then
			player:addAchievement("Number of the Beast")
		end
	else
		player:kv():remove("die-rolled-six")
	end

	item:transform(5791 + value)
	return true
end

for items = 5792, 5797 do
	die:id(items)
end

die:register()
